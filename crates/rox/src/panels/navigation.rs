//! The Navigation arrangement: views held as children with one shown at a time, and a strip on
//! one edge that lists them. On a left or right edge the strip is a rail of icons and labels
//! that folds to icons alone; on the top or bottom edge it's a row of text tabs; with no edge
//! there's no strip and only a caller switches views. Headings and dividers sit between the
//! entries, and an end slot holds one more panel at the strip's far end.
//!
//! A view's name is its key: the strip, and any caller that switches views, refer to it by
//! name, so reordering the children never breaks a reference. Commands and subjects live
//! outside this module. They reach it through [`NavigationPanel::show_view`],
//! [`NavigationPanel::toggle_fold`] and [`NavigationEvent`]. A heading can carry a block, the
//! user's pins or every playlist, drawn by [`pins`].

mod history;
pub mod pins;
pub mod steer;
pub(crate) mod tabs;

use std::cell::Cell;
use std::rc::Rc;
use std::sync::Arc;
use std::time::Instant;

use gpui::{
    AnyElement, AnyWindowHandle, App, Context, Corner, Div, Entity, EntityId, EventEmitter,
    FocusHandle, Focusable, FontWeight, KeyDownEvent, MouseButton, NavigationDirection, Pixels,
    SharedString, Subscription, TextRun, WeakEntity, Window, anchored, canvas, div, point,
    prelude::*, px, svg,
};
use gpui_component::button::{Button, ButtonVariants as _};
use gpui_component::input::{self, Input, InputEvent, InputState};
use gpui_component::menu::{ContextMenuExt as _, DropdownMenu as _, PopupMenu, PopupMenuItem};
use gpui_component::tooltip::Tooltip;
use gpui_component::{Disableable as _, Icon, Selectable as _, Sizable as _};
use rox_dock::{Panel, PanelEvent, PanelState, PanelView, TabPanel};
use rox_library::order::{Cut, Units};
use serde::de::DeserializeOwned;
use serde::{Deserialize, Deserializer, Serialize};

use crate::composite::{self, Slot};
use crate::panel_catalog as catalog;
use crate::workspace::Workspace;
use pins::{AddAction, Block, Pin};
use rox_core::settings;
use rox_design::assets::icons;
use rox_design::palette::{self, LetterCase, deferred};
use rox_design::tokens;
use rox_library::cue::PLUGIN_PREFIX;
use rox_panel_api::panel::{self, AppState, PanelChrome, PanelSettings, Query, Section};
use rox_panel_api::panel_settings;
use rox_panel_api::query::shared_query::SharedQueryEvent;
use rox_panel_kit::ui as settings_ui;
use rox_panel_kit::{OwnIcon, ScrubState, choices_shared, compact_icon_picker, picker};
use rox_panels::source_browser::SourceBrowserPanel;
use rox_services::catalog::{Library, LibraryEvent};
use rox_services::plugins;

/// Short on purpose: a view change is a swap in place, and a long fade reads as lag.
const FADE_SECS: f32 = 0.16;

const FOLDED_W: Pixels = px(48.);
const RAIL_MIN: f32 = 120.;
const RAIL_MAX: f32 = 480.;
const ENTRY_H: Pixels = px(32.);
const HEADER_H: Pixels = px(32.);
const TAB_H: Pixels = px(44.);
const TAB_PAD: f32 = 8.;
const TAB_GAP: f32 = 12.;
const CHEVRON_W: f32 = 32.;
const END_FLOOR: f32 = 28.;
const BAR_W: Pixels = px(3.);
/// A small icon button, which back and forward are.
const STEP_W: f32 = 24.;
/// The gap between a folded rail and the end slot's panel floating beside it.
const FLYOUT_GAP: Pixels = px(6.);
/// A small ghost button in the design-mode corners, with its gap.
const CHROME_BUTTON: f32 = 28.;

/// The index `remove_child` hands back for the end slot, so Undo puts a panel back there and
/// not among the views.
const END_IX: usize = usize::MAX;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum NavEdge {
    #[default]
    Left,
    Right,
    Top,
    Bottom,
    None,
}

impl NavEdge {
    pub fn rail(self) -> bool {
        matches!(self, NavEdge::Left | NavEdge::Right)
    }

    #[cfg_attr(not(test), expect(dead_code))]
    pub fn tabs(self) -> bool {
        matches!(self, NavEdge::Top | NavEdge::Bottom)
    }
}

/// Where the strip sits against the view: its axis and whether it comes first.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Placement {
    pub row: bool,
    pub strip_first: bool,
}

pub fn placement(edge: NavEdge) -> Option<Placement> {
    match edge {
        NavEdge::Left => Some(Placement {
            row: true,
            strip_first: true,
        }),
        NavEdge::Right => Some(Placement {
            row: true,
            strip_first: false,
        }),
        NavEdge::Top => Some(Placement {
            row: false,
            strip_first: true,
        }),
        NavEdge::Bottom => Some(Placement {
            row: false,
            strip_first: false,
        }),
        NavEdge::None => None,
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ActiveMark {
    #[default]
    Pill,
    Bar,
    Text,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum HeaderButton {
    Back,
    Forward,
    Fold,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum CountSource {
    Tracks,
    Albums,
    Artists,
    Genres,
    Playlists,
}

/// One child's entry: its name, which is also its key, and how the strip shows it.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct NavView {
    pub name: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub icon: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub count: Option<CountSource>,
    #[serde(default = "on", skip_serializing_if = "is_on")]
    pub strip: bool,
}

fn on() -> bool {
    true
}

fn is_on(value: &bool) -> bool {
    *value
}

impl NavView {
    pub fn named(name: impl Into<String>) -> Self {
        NavView {
            name: name.into(),
            icon: None,
            count: None,
            strip: true,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(untagged)]
pub enum StripEntry {
    View {
        view: String,
    },
    Heading {
        heading: String,
        /// What the heading's + makes.
        #[serde(
            default,
            deserialize_with = "pins::lenient_option",
            skip_serializing_if = "Option::is_none"
        )]
        add: Option<AddAction>,
        /// The list drawn under the heading.
        #[serde(
            default,
            deserialize_with = "pins::lenient_option",
            skip_serializing_if = "Option::is_none"
        )]
        block: Option<Block>,
    },
    Divider {
        divider: bool,
    },
    /// A row that runs a global command where a view row would show a view. It's never the
    /// active row.
    Command {
        command: String,
        /// Unset takes the command's own label.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        name: Option<String>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        icon: Option<String>,
    },
}

impl StripEntry {
    pub fn command(id: impl Into<String>) -> Self {
        StripEntry::Command {
            command: id.into(),
            name: None,
            icon: None,
        }
    }

    pub fn heading(label: impl Into<String>) -> Self {
        StripEntry::Heading {
            heading: label.into(),
            add: None,
            block: None,
        }
    }

    /// A heading named for `block`, its + making a playlist.
    pub fn block(block: Block) -> Self {
        StripEntry::Heading {
            heading: block.title().to_string(),
            add: Some(AddAction::Playlist),
            block: Some(block),
        }
    }

    fn names(&self, name: &str) -> bool {
        matches!(self, StripEntry::View { view } if view == name)
    }
}

/// An entry this build can't read is dropped, not the whole arrangement with it.
fn lenient<'de, D: Deserializer<'de>, T: DeserializeOwned>(d: D) -> Result<Vec<T>, D::Error> {
    let raw = Vec::<serde_json::Value>::deserialize(d)?;
    Ok(raw
        .into_iter()
        .filter_map(|value| serde_json::from_value(value).ok())
        .collect())
}

#[derive(Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct NavigationConfig {
    #[serde(flatten)]
    pub chrome: PanelChrome,
    pub edge: NavEdge,
    pub rail_width: f32,
    pub folded: bool,
    /// Below this width the rail draws folded without touching `folded`. Zero never folds it.
    pub fold_below: f32,
    pub case: LetterCase,
    pub active_mark: ActiveMark,
    pub counts: bool,
    #[serde(deserialize_with = "lenient")]
    pub header: Vec<HeaderButton>,
    pub end_slot: bool,
    /// The end slot's length along the strip. Zero fits it to its panel's minimum.
    pub end_size: f32,
    pub active: usize,
    #[serde(deserialize_with = "lenient")]
    pub views: Vec<NavView>,
    #[serde(deserialize_with = "lenient")]
    pub strip: Vec<StripEntry>,
    /// What a Pinned block lists, in order. A pin whose target is gone stays, marked.
    #[serde(deserialize_with = "lenient", skip_serializing_if = "Vec::is_empty")]
    pub pins: Vec<Pin>,
}

impl Default for NavigationConfig {
    fn default() -> Self {
        NavigationConfig {
            chrome: PanelChrome::default(),
            edge: NavEdge::default(),
            rail_width: 232.,
            folded: false,
            fold_below: 0.,
            case: LetterCase::default(),
            active_mark: ActiveMark::default(),
            counts: true,
            header: vec![HeaderButton::Fold],
            end_slot: false,
            end_size: 0.,
            active: 0,
            views: Vec::new(),
            strip: Vec::new(),
            pins: Vec::new(),
        }
    }
}

/// What a click on a folded rail's end slot icon does.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum EndClick {
    /// Unfolds the rail, so the end slot draws in place.
    Unfold,
    /// Floats the end slot's panel beside the rail. A width fold can't be clicked open: the
    /// rail would fold again on the next draw.
    Float,
}

impl NavigationConfig {
    /// Whether the rail draws folded in an arrangement `width` wide.
    pub fn folded_at(&self, width: f32) -> bool {
        self.edge.rail() && (self.folded || self.folded_by_width(width))
    }

    fn folded_by_width(&self, width: f32) -> bool {
        self.edge.rail() && self.fold_below > 0. && width < self.fold_below
    }

    /// Whether the end slot draws as one more icon at the rail's end, its panel not drawn.
    pub fn end_as_icon(&self, width: f32) -> bool {
        self.end_slot && self.folded_at(width)
    }

    pub fn end_click(&self, width: f32) -> EndClick {
        if self.folded_by_width(width) {
            EndClick::Float
        } else {
            EndClick::Unfold
        }
    }

    pub fn view_index(&self, name: &str) -> Option<usize> {
        self.views.iter().position(|view| view.name == name)
    }

    /// `base`, or `base` with the lowest number after it that no view has taken.
    pub fn unique_name(&self, base: &str) -> String {
        let base = base.trim();
        let base = if base.is_empty() { "View" } else { base };
        if self.view_index(base).is_none() {
            return base.to_string();
        }
        (2..)
            .map(|n| format!("{base} {n}"))
            .find(|name| self.view_index(name).is_none())
            .unwrap_or_default()
    }

    /// Settles the strip on the views: every reference names a view that's on the strip, once,
    /// and every view on the strip has an entry. `active` stays inside the views.
    pub fn normalize(&mut self) {
        let mut seen: Vec<String> = Vec::new();
        let views = &self.views;
        self.strip.retain(|entry| match entry {
            StripEntry::View { view } => {
                let shown = views.iter().any(|v| v.name == *view && v.strip);
                if !shown || seen.contains(view) {
                    return false;
                }
                seen.push(view.clone());
                true
            }
            _ => true,
        });
        for view in &self.views {
            if view.strip && !seen.contains(&view.name) {
                self.strip.push(StripEntry::View {
                    view: view.name.clone(),
                });
            }
        }
        self.active = self.active.min(self.views.len().saturating_sub(1));
    }

    /// The views in the order the strip lists them.
    pub fn strip_order(&self) -> Vec<usize> {
        self.strip
            .iter()
            .filter_map(|entry| match entry {
                StripEntry::View { view } => self.view_index(view),
                _ => None,
            })
            .collect()
    }

    /// Refuses a name another view holds, or an empty one.
    pub fn rename_view(&mut self, ix: usize, name: &str) -> bool {
        let name = name.trim();
        if name.is_empty() || ix >= self.views.len() {
            return false;
        }
        if let Some(other) = self.view_index(name) {
            return other == ix;
        }

        let old = std::mem::replace(&mut self.views[ix].name, name.to_string());
        for entry in self.strip.iter_mut() {
            if let StripEntry::View { view } = entry
                && *view == old
            {
                *view = name.to_string();
            }
        }
        true
    }

    /// Drops the view and its strip entry. Returns them, with where the entry stood.
    pub fn remove_view(&mut self, ix: usize) -> Option<(NavView, Option<usize>)> {
        if ix >= self.views.len() {
            return None;
        }
        let view = self.views.remove(ix);
        let at = self.strip.iter().position(|entry| entry.names(&view.name));
        if let Some(at) = at {
            self.strip.remove(at);
        }

        if self.active > ix || self.active >= self.views.len() {
            self.active = self.active.saturating_sub(1);
        }
        Some((view, at))
    }

    /// Puts a view in at `ix`, its strip entry at `at` or the strip's end.
    pub fn insert_view(&mut self, ix: usize, mut view: NavView, at: Option<usize>) {
        let ix = ix.min(self.views.len());
        view.name = self.unique_name(&view.name);
        if view.strip {
            let entry = StripEntry::View {
                view: view.name.clone(),
            };
            match at {
                Some(at) => self.strip.insert(at.min(self.strip.len()), entry),
                None => self.strip.push(entry),
            }
        }
        self.views.insert(ix, view);
    }

    /// Where a view added from strip entry `at`'s menu goes: right after a view, command or
    /// divider, at the end of a heading's section, and right under a block's list.
    pub fn add_spot(&self, at: usize) -> usize {
        match self.strip.get(at) {
            None => self.strip.len(),

            // A heading's section runs to the next heading or divider.
            Some(StripEntry::Heading { block: None, .. }) => self.strip[at + 1..]
                .iter()
                .position(|entry| {
                    matches!(
                        entry,
                        StripEntry::Heading { .. } | StripEntry::Divider { .. }
                    )
                })
                .map_or(self.strip.len(), |n| at + 1 + n),

            Some(_) => at + 1,
        }
    }

    pub fn move_entry(&mut self, at: usize, up: bool) {
        let other = if up { at.wrapping_sub(1) } else { at + 1 };
        if at < self.strip.len() && other < self.strip.len() {
            self.strip.swap(at, other);
        }
    }

    pub fn set_on_strip(&mut self, ix: usize, shown: bool) {
        let Some(view) = self.views.get_mut(ix) else {
            return;
        };
        view.strip = shown;
        self.normalize();
    }

    pub fn has_block(&self, block: Block) -> bool {
        self.strip
            .iter()
            .any(|entry| matches!(entry, StripEntry::Heading { block: Some(b), .. } if *b == block))
    }

    /// Adds `pin` at the end. False when it's pinned already.
    pub fn pin(&mut self, pin: Pin) -> bool {
        if self.pins.contains(&pin) {
            return false;
        }
        self.pins.push(pin);
        true
    }

    pub fn unpin(&mut self, pin: &Pin) -> bool {
        let before = self.pins.len();
        self.pins.retain(|kept| kept != pin);
        self.pins.len() != before
    }

    pub fn move_pin(&mut self, at: usize, up: bool) {
        let other = if up { at.wrapping_sub(1) } else { at + 1 };
        if at < self.pins.len() && other < self.pins.len() {
            self.pins.swap(at, other);
        }
    }

    fn end_extent(&self, along: Pixels) -> Pixels {
        if self.end_size > 0. {
            px(self.end_size)
        } else {
            along.max(px(END_FLOOR))
        }
    }

    fn label(&self, name: &str) -> SharedString {
        match self.case {
            LetterCase::AsWritten => SharedString::from(name.to_string()),
            LetterCase::Upper => SharedString::from(name.to_uppercase()),
        }
    }
}

/// The plugin source an External Sources view browses, as the `plugin:` id that names it.
fn plugin_source(child: &Arc<dyn PanelView>, cx: &App) -> Option<String> {
    let browser = child.view().downcast::<SourceBrowserPanel>().ok()?;
    let source = browser.read(cx).source();
    source
        .starts_with(PLUGIN_PREFIX)
        .then(|| source.to_string())
}

/// A plugin source's own icon while the plugin runs. `plugins::icon` answers for any folder
/// that loaded, switched on or not.
fn running_icon(source: &str) -> Option<SharedString> {
    let id = source.strip_prefix(PLUGIN_PREFIX)?;
    plugins::is_running(id)
        .then(|| plugins::icon(source))
        .flatten()
}

/// A view or command row on a rail: an icon, and its name and count unless folded. `active`
/// carries the mark and edge when it's the showing view.
fn rail_entry(
    id: impl Into<gpui::ElementId>,
    label: SharedString,
    icon: impl Into<SharedString>,
    count: Option<usize>,
    active: Option<(ActiveMark, NavEdge)>,
    folded: bool,
) -> gpui::Stateful<Div> {
    let mark = active.map(|(mark, _)| mark);
    let text = if active.is_some() {
        palette::text_bright()
    } else {
        palette::text()
    };
    let glyph = match mark {
        Some(mark) if mark != ActiveMark::Text => palette::accent(),
        _ => text,
    };

    div()
        .id(id)
        .relative()
        .h(if folded { FOLDED_W - px(8.) } else { ENTRY_H })
        .flex_none()
        .flex()
        .flex_row()
        .items_center()
        .gap(tokens::SPACE_SM)
        .map(|d| {
            if folded {
                d.justify_center()
            } else {
                d.px(tokens::SPACE_SM)
            }
        })
        .rounded(tokens::RADIUS)
        .cursor_pointer()
        .text_sm()
        .text_color(text)
        .when(active.is_none(), |d| {
            d.hover(|d| d.bg(palette::bg_control_hover()))
        })
        .when(mark == Some(ActiveMark::Pill), |d| {
            d.bg(palette::alpha(palette::accent(), 0x2e))
        })
        .when(mark.is_some_and(|mark| mark != ActiveMark::Pill), |d| {
            d.font_weight(FontWeight::BOLD)
        })
        .when_some(
            active.filter(|(mark, _)| *mark == ActiveMark::Bar),
            |d, (_, edge)| {
                d.child(
                    div()
                        .absolute()
                        .top(px(6.))
                        .bottom(px(6.))
                        .w(BAR_W)
                        .rounded_full()
                        .bg(palette::accent())
                        .map(|d| {
                            if edge == NavEdge::Right {
                                d.right_0()
                            } else {
                                d.left_0()
                            }
                        }),
                )
            },
        )
        .child(
            svg()
                .path(icon.into())
                .size(px(16.))
                .flex_none()
                .text_color(glyph),
        )
        .when(!folded, |d| {
            d.child(div().flex_1().min_w_0().truncate().child(label.clone()))
                .children(count.map(|n| {
                    div()
                        .flex_none()
                        .text_xs()
                        .font_weight(FontWeight::NORMAL)
                        .text_color(palette::text_muted())
                        .child(rox_i18n::format::format_int(n as i64))
                }))
        })
        .when(folded, |d| {
            d.tooltip(move |window, cx| Tooltip::new(label.clone()).build(window, cx))
        })
}

/// `panel` and every panel the arrangements under it hold, outermost first.
fn panels_in(
    panel: &Arc<dyn PanelView>,
    depth: usize,
    out: &mut Vec<Arc<dyn PanelView>>,
    cx: &App,
) {
    out.push(panel.clone());
    if depth >= pins::DEEPEST {
        return;
    }
    for child in composite::hosted_children(panel, cx)
        .into_iter()
        .flatten()
        .flatten()
    {
        panels_in(&child, depth + 1, out, cx);
    }
}

/// How many tabs of `widths` fit in `room`, leaving space for the overflow chevron when not
/// all of them do.
pub fn tabs_that_fit(widths: &[f32], gap: f32, room: f32) -> usize {
    let total: f32 = widths.iter().sum::<f32>() + gap * widths.len().saturating_sub(1) as f32;
    if total <= room {
        return widths.len();
    }

    let room = room - CHEVRON_W;
    let mut used = 0.;
    for (n, width) in widths.iter().enumerate() {
        let next = used + width + if n > 0 { gap } else { 0. };
        if next > room {
            return n;
        }
        used = next;
    }
    widths.len()
}

/// The next view along `order` from `at`, clamped at the ends.
pub fn step(order: &[usize], at: Option<usize>, delta: isize) -> Option<usize> {
    if order.is_empty() {
        return None;
    }
    let Some(pos) = at.and_then(|at| order.iter().position(|ix| *ix == at)) else {
        return order.first().copied();
    };
    let pos = (pos as isize + delta).clamp(0, order.len() as isize - 1) as usize;
    Some(order[pos])
}

/// The next view along `order` from `at`, wrapping round at the ends.
pub fn cycle(order: &[usize], at: Option<usize>, delta: isize) -> Option<usize> {
    if order.is_empty() {
        return None;
    }
    let Some(pos) = at.and_then(|at| order.iter().position(|ix| *ix == at)) else {
        return order.first().copied();
    };
    let len = order.len() as isize;
    Some(order[(pos as isize + delta).rem_euclid(len) as usize])
}

/// A view change, for whatever keeps a history or lights a button.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum NavigationEvent {
    ViewChanged { from: Option<String>, to: String },
}

/// The children and the switching between them, kept apart from the strip so the switching can
/// be exercised without an app behind it.
pub struct Deck {
    pub config: NavigationConfig,
    views: Vec<Arc<dyn PanelView>>,
    end: Slot,
    leaving: Option<usize>,
    fade_at: Instant,
    /// A removed view's entry and strip place, for Undo to put back with the panel.
    removed: Vec<(usize, NavView, Option<usize>)>,
    pub history: history::History,
}

impl Deck {
    /// Pairs the restored children with the saved entries: the views in order, then the end
    /// slot when `end_slot` is set. A child with no entry gets one named for it.
    pub fn restore(mut config: NavigationConfig, slots: Vec<Slot>, cx: &App) -> Self {
        let mut slots = slots;
        let end = match config.end_slot {
            true => slots.pop().flatten(),
            false => None,
        };

        let saved = std::mem::take(&mut config.views);
        let mut views = Vec::new();
        for (ix, slot) in slots.into_iter().enumerate() {
            let Some(child) = slot else {
                continue;
            };
            let entry = saved
                .get(ix)
                .cloned()
                .unwrap_or_else(|| NavView::named(composite::child_name(&child, cx)));
            let name = config.unique_name(&entry.name);
            config.views.push(NavView { name, ..entry });
            views.push(child);
        }

        config.end_slot = end.is_some();
        config.normalize();
        Deck {
            config,
            views,
            end,
            leaving: None,
            fade_at: past(),
            removed: Vec::new(),
            history: history::History::default(),
        }
    }

    #[cfg_attr(not(test), expect(dead_code))]
    pub fn views(&self) -> &[Arc<dyn PanelView>] {
        &self.views
    }

    #[cfg_attr(not(test), expect(dead_code))]
    pub fn end(&self) -> &Slot {
        &self.end
    }

    pub fn active(&self) -> Option<&Arc<dyn PanelView>> {
        self.views.get(self.config.active)
    }

    pub fn active_name(&self) -> Option<&str> {
        self.config
            .views
            .get(self.config.active)
            .map(|view| view.name.as_str())
    }

    /// The views, then the end slot when there is one.
    pub fn children(&self) -> impl Iterator<Item = &Arc<dyn PanelView>> {
        self.views.iter().chain(self.end.iter())
    }

    pub fn dump_children(&self, cx: &App) -> Vec<PanelState> {
        let mut slots: Vec<Slot> = self.views.iter().cloned().map(Some).collect();
        if self.end.is_some() {
            slots.push(self.end.clone());
        }
        composite::dump_slots(&slots, cx)
    }

    /// Shows view `target`, starting the fade from the one showing. Returns the change, or
    /// `None` when `target` is already showing or isn't a view.
    pub fn show(
        &mut self,
        target: usize,
        window: &mut Window,
        cx: &mut App,
    ) -> Option<NavigationEvent> {
        if target >= self.views.len() || target == self.config.active {
            return None;
        }

        let from = self.active_name().map(str::to_string);
        if let Some(child) = self.views.get(self.config.active) {
            child.set_active(false, window, cx);
        }
        self.leaving = Some(self.config.active);
        self.fade_at = Instant::now();
        self.config.active = target;
        self.views[target].set_active(true, window, cx);

        let to = self.config.views[target].name.clone();
        self.history.record(from.as_deref(), &to);
        Some(NavigationEvent::ViewChanged { from, to })
    }

    /// Steps the history back or forward and shows the view it lands on. A step adds no entry.
    pub fn step(
        &mut self,
        back: bool,
        window: &mut Window,
        cx: &mut App,
    ) -> Option<NavigationEvent> {
        let config = &self.config;
        let entry = self
            .history
            .step(back, |name| config.view_index(name).is_some())?;
        let target = self.config.view_index(&entry.view)?;
        self.show(target, window, cx)
    }

    /// The view `id` is, or None for the end slot or a panel this deck doesn't hold.
    pub fn view_of(&self, id: EntityId) -> Option<usize> {
        self.position(id)
    }

    #[cfg_attr(not(test), expect(dead_code))]
    pub fn show_named(
        &mut self,
        name: &str,
        window: &mut Window,
        cx: &mut App,
    ) -> Option<NavigationEvent> {
        let target = self.config.view_index(name)?;
        self.show(target, window, cx)
    }

    /// The view fading out and how far the fade has come, while one is.
    pub fn fade(&self) -> Option<(usize, f32)> {
        let leaving = self.leaving?;
        if leaving == self.config.active || leaving >= self.views.len() {
            return None;
        }
        let u = settings::motion_progress(self.fade_at, FADE_SECS);
        (u < 1.).then_some((leaving, u))
    }

    /// Drops any fade, for a change that moves the views under it.
    fn settle(&mut self) {
        self.leaving = None;
    }

    /// Adds a view named for `panel`, its strip entry where a view added from entry `after`'s
    /// menu goes, or at the strip's end. Returns its index.
    pub fn add(&mut self, panel: Arc<dyn PanelView>, after: Option<usize>, cx: &App) -> usize {
        let name = composite::child_name(&panel, cx);
        let ix = self.views.len();
        let at = after.map(|at| self.config.add_spot(at));
        self.config.insert_view(ix, NavView::named(name), at);
        self.views.push(panel);
        self.settle();
        ix
    }

    pub fn set_end(&mut self, panel: Slot) {
        self.end = panel;
        self.config.end_slot = self.end.is_some();
    }

    pub fn replace(&mut self, old: EntityId, new: Arc<dyn PanelView>) -> bool {
        if self
            .end
            .as_ref()
            .is_some_and(|end| end.view().entity_id() == old)
        {
            self.end = Some(new);
            return true;
        }
        let Some(ix) = self.position(old) else {
            return false;
        };
        self.views[ix] = new;
        self.settle();
        true
    }

    fn position(&self, id: EntityId) -> Option<usize> {
        self.views
            .iter()
            .position(|view| view.view().entity_id() == id)
    }

    pub fn take(&mut self, old: EntityId) -> Option<(usize, Arc<dyn PanelView>)> {
        if self
            .end
            .as_ref()
            .is_some_and(|end| end.view().entity_id() == old)
        {
            let end = self.end.take()?;
            self.config.end_slot = false;
            return Some((END_IX, end));
        }

        let ix = self.position(old)?;
        let child = self.views.remove(ix);
        if let Some((entry, at)) = self.config.remove_view(ix) {
            self.removed.push((ix, entry, at));
        }
        self.settle();
        Some((ix, child))
    }

    /// Puts a closed child back where it was, with its entry when this deck still holds it.
    pub fn refill(&mut self, ix: usize, panel: Arc<dyn PanelView>, cx: &App) -> bool {
        if ix == END_IX {
            if self.end.is_some() {
                return false;
            }
            self.set_end(Some(panel));
            return true;
        }

        let ix = ix.min(self.views.len());
        let kept = self
            .removed
            .iter()
            .rposition(|(at, _, _)| *at == ix)
            .map(|pos| self.removed.remove(pos));
        let (entry, at) = match kept {
            Some((_, entry, at)) => (entry, at),
            None => (NavView::named(composite::child_name(&panel, cx)), None),
        };
        self.config.insert_view(ix, entry, at);
        self.views.insert(ix, panel);
        self.config.active = ix;
        self.settle();
        true
    }
}

fn past() -> Instant {
    Instant::now() - std::time::Duration::from_secs_f32(FADE_SECS)
}

#[derive(Default)]
struct Counts {
    /// Which rows the shared query leaves, `None` when it leaves them all.
    hits: Option<Vec<bool>>,
    tracks: usize,
    albums: usize,
    artists: usize,
    genres: usize,
}

impl Counts {
    fn of(library: &Library, hits: Option<Vec<bool>>) -> Self {
        let left = hits.as_deref();
        let units = |cut| {
            library
                .units(cut)
                .map_or(0, |units| units_left(&units, left))
        };

        Counts {
            tracks: match left {
                Some(hits) => hits.iter().filter(|&&hit| hit).count(),
                None => library.projection().map_or(0, |p| p.len()),
            },
            albums: units(Cut::Album),
            artists: units(Cut::Artist),
            genres: units(Cut::GenreTerm),
            hits,
        }
    }
}

/// How many units keep a track.
fn units_left(units: &Units, hits: Option<&[bool]>) -> usize {
    let Some(hits) = hits else {
        return units.len();
    };

    (0..units.len() as u32)
        .filter(|&unit| units.rows(unit).iter().any(|&row| hits[row as usize]))
        .count()
}

/// How many playlists keep a track.
fn playlists_left(library: &Library, hits: Option<&[bool]>) -> usize {
    let playlists = library.playlists();
    let Some(hits) = hits else {
        return playlists.len();
    };

    playlists
        .iter()
        .filter(|playlist| {
            library
                .playlist_ids(playlist.id)
                .into_iter()
                .filter_map(|id| library.row_of(id))
                .any(|row| hits[row as usize])
        })
        .count()
}

/// What a row on the strip is, resolved against the views.
#[derive(Clone)]
enum Row {
    View(usize),
    Heading(usize, SharedString, Option<AddAction>),
    /// The list the heading at a strip index carries, drawn under it on a rail.
    Block(usize, Block),
    Divider(usize),
    Command(usize),
}

/// `rows` without the headings at the strip indexes in `gone`, and without their blocks.
fn without_sections(mut rows: Vec<Row>, gone: &[usize]) -> Vec<Row> {
    rows.retain(|row| match row {
        Row::Heading(at, ..) | Row::Block(at, _) => !gone.contains(at),
        _ => true,
    });
    rows
}

/// A text field on the settings page and what it edits.
#[derive(Clone, PartialEq)]
enum Field {
    View(String),
    Heading(usize, String),
    Command(usize, String),
}

struct Fields {
    window: AnyWindowHandle,
    made_for: Vec<Field>,
    inputs: Vec<Entity<InputState>>,
    _events: Vec<Subscription>,
}

pub struct NavigationPanel {
    state: AppState,
    workspace: WeakEntity<Workspace>,
    deck: Deck,
    pending: Option<usize>,
    cursor: Option<usize>,
    width: Rc<Cell<f32>>,
    strip_len: Rc<Cell<f32>>,
    counts: Option<(u64, Counts)>,
    playlists: Option<usize>,
    fields: Option<Fields>,
    rail_scrub: ScrubState,
    fold_scrub: ScrubState,
    end_scrub: ScrubState,
    value_edit: panel::ValueEdit,
    focus: FocusHandle,
    rail_scroll: gpui::ScrollHandle,
    tab_panel: Option<WeakEntity<TabPanel>>,
    introduced: bool,
    /// The end slot's panel floats beside a rail folded by width, since a click can't unfold it.
    end_flyout: bool,
    /// Moves focus into the end slot's panel once it draws.
    focus_end: bool,
    /// Where the end slot's icon drew, in window coordinates, for the flyout to sit beside.
    end_at: Rc<Cell<Option<gpui::Bounds<Pixels>>>>,
    shelf: pins::Shelf,
    _library: Subscription,
    _query: Subscription,
    _thumbs: Subscription,
}

impl NavigationPanel {
    pub fn new(
        state: AppState,
        workspace: WeakEntity<Workspace>,
        config: NavigationConfig,
        cx: &mut Context<Self>,
    ) -> Self {
        Self::restore(state, workspace, config, Vec::new(), cx)
    }

    pub fn restore(
        state: AppState,
        workspace: WeakEntity<Workspace>,
        config: NavigationConfig,
        slots: Vec<Slot>,
        cx: &mut Context<Self>,
    ) -> Self {
        let deck = Deck::restore(config, slots, cx);
        let _library = cx.subscribe(
            &state.library,
            |this: &mut Self, _, event: &LibraryEvent, cx| {
                if matches!(event, LibraryEvent::PlaylistsChanged | LibraryEvent::Opened) {
                    this.playlists = None;
                }
                let blocks = this.shelf.on_library(event) && this.blocks_shown();
                let counted = matches!(
                    event,
                    LibraryEvent::Updated | LibraryEvent::Opened | LibraryEvent::PlaylistsChanged
                ) && this.counts_shown();
                if counted || blocks {
                    cx.notify();
                }
            },
        );
        let _query = cx.subscribe(
            &state.query,
            |this: &mut Self, _, _: &SharedQueryEvent, cx| {
                this.counts = None;
                if this.counts_shown() {
                    cx.notify();
                }
            },
        );
        let _thumbs = cx.observe(&state.thumbs, |this: &mut Self, _, cx| {
            if this.blocks_shown() {
                cx.notify();
            }
        });
        NavigationPanel {
            state,
            workspace,
            deck,
            pending: None,
            cursor: None,
            width: Rc::new(Cell::new(f32::MAX)),
            strip_len: Rc::new(Cell::new(0.)),
            counts: None,
            playlists: None,
            fields: None,
            rail_scrub: ScrubState::default(),
            fold_scrub: ScrubState::default(),
            end_scrub: ScrubState::default(),
            value_edit: panel::ValueEdit::default(),
            focus: cx.focus_handle().tab_stop(true),
            rail_scroll: gpui::ScrollHandle::default(),
            tab_panel: None,
            introduced: false,
            end_flyout: false,
            focus_end: false,
            end_at: Rc::new(Cell::new(None)),
            shelf: pins::Shelf::default(),
            _library,
            _query,
            _thumbs,
        }
    }

    /// Every child, the end slot's included, in the order the composition lists them.
    pub fn children(&self) -> Vec<Slot> {
        self.deck.children().cloned().map(Some).collect()
    }

    pub fn view_names(&self) -> Vec<String> {
        self.deck
            .config
            .views
            .iter()
            .map(|view| view.name.clone())
            .collect()
    }

    pub fn active_view(&self) -> Option<&str> {
        self.deck.active_name()
    }

    /// Shows the view named `name`. False when no view goes by it.
    pub fn show_view(&mut self, name: &str, window: &mut Window, cx: &mut Context<Self>) -> bool {
        let Some(ix) = self.deck.config.view_index(name) else {
            return false;
        };
        self.go(ix, window, cx);
        true
    }

    /// Steps the history back or forward. False when there's nowhere to go.
    pub fn step_history(
        &mut self,
        back: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> bool {
        let Some(event) = self.deck.step(back, window, cx) else {
            return false;
        };
        self.switched(event, window, cx);
        true
    }

    /// Shows the next or previous view along the strip, round from the end to the start.
    pub fn step_view(&mut self, delta: isize, window: &mut Window, cx: &mut Context<Self>) -> bool {
        let order = self.deck.config.strip_order();
        let active = self.deck.config.active;
        let Some(next) = cycle(&order, Some(active), delta).filter(|next| *next != active) else {
            return false;
        };
        self.go(next, window, cx);
        true
    }

    /// Whether `child` is the view showing. None for the panel in the end slot, which always is.
    pub fn shows(&self, child: EntityId) -> Option<bool> {
        let ix = self.deck.view_of(child)?;
        Some(ix == self.deck.config.active)
    }

    /// Shows the view holding `child`, for a search that found a panel there.
    pub fn reveal(&mut self, child: EntityId, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(ix) = self.deck.view_of(child) {
            self.go(ix, window, cx);
        }
    }

    /// [`Self::show_view`] for a caller with no window at hand: the switch lands on the next
    /// render.
    pub fn request_view(&mut self, name: &str, cx: &mut Context<Self>) -> bool {
        let Some(ix) = self.deck.config.view_index(name) else {
            return false;
        };
        self.pending = Some(ix);
        cx.notify();
        true
    }

    pub fn toggle_fold(&mut self, cx: &mut Context<Self>) {
        self.edit(cx, |config| config.folded = !config.folded);
    }

    fn go(&mut self, ix: usize, window: &mut Window, cx: &mut Context<Self>) {
        let Some(event) = self.deck.show(ix, window, cx) else {
            return;
        };
        self.switched(event, window, cx);
    }

    fn switched(&mut self, event: NavigationEvent, window: &mut Window, cx: &mut Context<Self>) {
        self.restate_selection(cx);
        composite::layout_changed(&self.tab_panel, cx);
        self.cursor = Some(self.deck.config.active);
        steer::note_used(&cx.entity(), window, cx);
        steer::views_changed(cx);
        cx.emit(event);
        cx.notify();
    }

    /// The selection is shared by every view, so a list following it would show what was
    /// picked in the view before. A shown view holding such a list has its grid hand over its
    /// own pick again, so the list matches the grid beside it.
    fn restate_selection(&self, cx: &mut App) {
        let Some(view) = self.deck.active().cloned() else {
            return;
        };
        let mut panels = Vec::new();
        panels_in(&view, 0, &mut panels, cx);

        let follows = panels.iter().any(|panel| {
            panel
                .view()
                .downcast::<rox_panels::library::LibraryPanel>()
                .is_ok_and(|list| list.read(cx).follows_selection())
        });
        if !follows {
            return;
        }

        for panel in panels {
            let view = panel.view();
            if let Ok(grid) = view.clone().downcast::<rox_panels::grid::GridPanel>() {
                grid.update(cx, |grid, cx| grid.restate_selection(cx));
                return;
            }
            if let Ok(grid) = view.downcast::<rox_panels::artist_grid::ArtistGridPanel>() {
                grid.update(cx, |grid, cx| grid.restate_selection(cx));
                return;
            }
        }
    }

    fn edit(&mut self, cx: &mut Context<Self>, edit: impl FnOnce(&mut NavigationConfig)) {
        composite::edit_config(&mut self.deck.config, &self.tab_panel, cx, edit);
        cx.notify();
    }

    fn children_changed(&mut self, cx: &mut Context<Self>) {
        self.introduced = false;
        composite::layout_changed(&self.tab_panel, cx);
        cx.notify();
    }

    fn add(
        &mut self,
        panel: Arc<dyn PanelView>,
        after: Option<usize>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let ix = self.deck.add(panel, after, cx);
        self.children_changed(cx);
        if ix == 0 {
            self.deck.views[0].set_active(true, window, cx);
        } else {
            self.go(ix, window, cx);
        }
    }

    fn set_end(&mut self, panel: Slot, cx: &mut Context<Self>) {
        self.deck.set_end(panel);
        self.children_changed(cx);
    }

    fn replace_view(&mut self, ix: usize, panel: Arc<dyn PanelView>, cx: &mut Context<Self>) {
        let Some(old) = self.deck.views.get(ix).map(|view| view.view().entity_id()) else {
            return;
        };
        self.deck.replace(old, panel);
        self.children_changed(cx);
    }

    fn remove_view(&mut self, ix: usize, window: &mut Window, cx: &mut Context<Self>) {
        let Some(child) = self.deck.views.get(ix) else {
            return;
        };
        let id = child.view().entity_id();

        let this = cx.entity().downgrade();
        composite::close_hosted_later(id, window, cx, move |window, cx| {
            this.update(cx, |this, cx| {
                if let Some((_, child)) = this.deck.take(id) {
                    child.on_removed(window, cx);
                    this.children_changed(cx);
                }
            })
            .ok();
        });
    }

    fn counts_shown(&self) -> bool {
        let config = &self.deck.config;
        config.counts && config.views.iter().any(|view| view.count.is_some())
    }

    /// How many of `source` the shared query leaves.
    fn count(&mut self, source: CountSource, cx: &App) -> usize {
        let library = self.state.library.read(cx);
        let generation = library.projection_gen();
        if self.counts.as_ref().is_none_or(|(at, _)| *at != generation) {
            let query = self.state.query.read(cx);
            let hits = library
                .projection()
                .and_then(|p| rox_panels::hits(p, query.text(), query.filter()));
            self.counts = Some((generation, Counts::of(library, hits)));
            self.playlists = None;
        }
        let Some((_, counts)) = &self.counts else {
            return 0;
        };

        match source {
            CountSource::Tracks => counts.tracks,
            CountSource::Albums => counts.albums,
            CountSource::Artists => counts.artists,
            CountSource::Genres => counts.genres,

            CountSource::Playlists => {
                let hits = counts.hits.as_deref();
                *self
                    .playlists
                    .get_or_insert_with(|| playlists_left(library, hits))
            }
        }
    }

    fn icon_of(&self, ix: usize, cx: &App) -> SharedString {
        let saved = self
            .deck
            .config
            .views
            .get(ix)
            .and_then(|view| view.icon.as_deref());

        // Only a catalog glyph or a running plugin's own icon draws: the value comes from a
        // layout anyone could have written, and a plugin token names an icon, never a path.
        if let Some(saved) = saved {
            if let Some(path) = icons::CATALOG.iter().find(|p| **p == saved) {
                return SharedString::from(*path);
            }
            if saved.starts_with(PLUGIN_PREFIX) {
                return running_icon(saved).unwrap_or_else(|| icons::PLUG.into());
            }
        }

        let child = self.deck.views.get(ix);
        if let Some(own) = child
            .and_then(|child| plugin_source(child, cx))
            .and_then(|source| running_icon(&source))
        {
            return own;
        }
        child
            .and_then(|child| catalog::def_for(child.panel_name(cx)))
            .map_or(icons::SQUARE_DASHED, |def| def.icon)
            .into()
    }

    /// The icon of the plugin a view browses, offered beside the catalog while it runs.
    fn own_icon(&self, ix: usize, cx: &App) -> Option<OwnIcon> {
        let source = plugin_source(self.deck.views.get(ix)?, cx)?;
        let path = running_icon(&source)?;
        let (_, label) = plugins::live_sources()
            .into_iter()
            .find(|(live, _)| *live == source)?;

        Some(OwnIcon {
            label: rox_i18n::t!("navigation-icon-own", plugin = label),
            value: source.into(),
            path,
        })
    }

    /// The command a strip entry runs, with the name and icon its row draws.
    fn command_row(&self, at: usize) -> Option<(String, SharedString, &'static str)> {
        let config = &self.deck.config;
        let Some(StripEntry::Command {
            command,
            name,
            icon,
        }) = config.strip.get(at)
        else {
            return None;
        };

        let label = match name {
            Some(name) => config.label(name),
            None => config.label(&crate::keymap::action_label(command)),
        };
        // Only a catalog glyph draws: the path comes from a layout anyone could have written.
        let icon = icon
            .as_deref()
            .and_then(|path| icons::CATALOG.iter().find(|p| **p == path).copied())
            .or_else(|| {
                crate::keymap::command(crate::keymap::split(command).0)
                    .map(|command| command.group.icon())
            })
            .unwrap_or(icons::SQUARE_DASHED);
        Some((command.clone(), label, icon))
    }

    /// The strip takes the focus first, so the command dispatches from inside the workspace and
    /// reaches its handlers.
    fn run_command(&mut self, command: &str, window: &mut Window, cx: &mut Context<Self>) {
        window.focus(&self.focus);
        crate::keymap::dispatch(command, window, cx);
    }

    fn rows(&self) -> Vec<Row> {
        let config = &self.deck.config;
        let mut rows = Vec::new();
        for (at, entry) in config.strip.iter().enumerate() {
            match entry {
                StripEntry::View { view } => rows.extend(config.view_index(view).map(Row::View)),

                StripEntry::Heading {
                    heading,
                    add,
                    block,
                } => {
                    rows.push(Row::Heading(at, SharedString::from(heading.clone()), *add));
                    rows.extend(block.map(|block| Row::Block(at, block)));
                }

                StripEntry::Divider { .. } => rows.push(Row::Divider(at)),

                StripEntry::Command { .. } => rows.push(Row::Command(at)),
            }
        }
        rows
    }

    fn on_key(
        &mut self,
        event: &KeyDownEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> bool {
        let modifiers = event.keystroke.modifiers;
        if modifiers.control
            || modifiers.alt
            || modifiers.platform
            || modifiers.function
            || modifiers.shift
        {
            return false;
        }

        let rail = self.deck.config.edge.rail();
        let order = self.deck.config.strip_order();
        let at = self.cursor.or(Some(self.deck.config.active));
        let moved = match event.keystroke.key.as_str() {
            "up" if rail => step(&order, at, -1),
            "down" if rail => step(&order, at, 1),
            "left" if !rail => step(&order, at, -1),
            "right" if !rail => step(&order, at, 1),
            "home" => order.first().copied(),
            "end" => order.last().copied(),
            "enter" | "space" => {
                if let Some(at) = at {
                    self.go(at, window, cx);
                }
                return true;
            }
            "tab" => {
                if let Some(child) = self.deck.active() {
                    window.focus(&child.focus_handle(cx));
                }
                return true;
            }
            _ => return false,
        };

        self.cursor = moved;
        cx.notify();
        true
    }

    fn body(&mut self, window: &mut Window, cx: &mut Context<Self>) -> Div {
        let title = rox_i18n::t!("navigation-title");
        composite::report_hosted(
            self.deck.children(),
            self.deck.config.chrome.title.as_deref().unwrap_or(&title),
            cx,
        );
        if let Some(ix) = self.pending.take() {
            self.go(ix, window, cx);
        }

        let level = composite::level(cx.entity_id(), cx);
        let root = div()
            .size_full()
            .relative()
            .overflow_hidden()
            .bg(palette::bg_root())
            .flex();

        if self.deck.views.is_empty() {
            let weak = cx.entity().downgrade();
            let empty = composite::empty_slot(
                "navigation-add-first",
                self.state.clone(),
                self.workspace.clone(),
                cx.entity_id(),
                move |panel, window, cx| {
                    if let Some(this) = weak.upgrade() {
                        this.update(cx, |this, cx| this.add(panel, None, window, cx));
                    }
                },
            );
            let root = root.track_focus(&self.focus).child(empty);
            if self.deck.config.chrome.controls_hidden() {
                return root;
            }
            let parent = composite::parent_button(rox_i18n::t!("navigation-title"), window, cx);
            return root.child(composite::parent_controls(level).child(parent));
        }

        let width = window
            .render_bounds(cx.entity_id())
            .map(|bounds| f32::from(bounds.size.width))
            .unwrap_or_else(|| self.width.get());
        let folded = self.deck.config.folded_at(width);
        let end_icon = self.deck.config.end_as_icon(width);
        if !end_icon || self.deck.config.end_click(width) != EndClick::Float {
            self.end_flyout = false;
        }

        // The mouse's side buttons step the Navigation under the pointer, the innermost first.
        // One with nowhere to go lets the press reach the Navigation around it.
        let root = root
            .on_mouse_down(
                MouseButton::Navigate(NavigationDirection::Back),
                cx.listener(|this, _, window, cx| {
                    if this.step_history(true, window, cx) {
                        cx.stop_propagation();
                    }
                }),
            )
            .on_mouse_down(
                MouseButton::Navigate(NavigationDirection::Forward),
                cx.listener(|this, _, window, cx| {
                    if this.step_history(false, window, cx) {
                        cx.stop_propagation();
                    }
                }),
            )
            .capture_any_mouse_down(cx.listener(|_, _, window, cx| {
                steer::note_used(&cx.entity(), window, cx);
            }));
        if self.holds_focus(window, cx) {
            steer::note_used(&cx.entity(), window, cx);
        }

        let area = self.view_area(window, cx);
        let root = match placement(self.deck.config.edge) {
            None => root.track_focus(&self.focus).child(area),
            Some(place) => {
                let strip = self.strip(folded, end_icon, window, cx);
                let root = if place.row {
                    root.flex_row()
                } else {
                    root.flex_col()
                };
                if place.strip_first {
                    root.child(strip).child(area)
                } else {
                    root.child(area).child(strip)
                }
            }
        };

        if self.focus_end && (!end_icon || self.end_flyout) {
            self.focus_end = false;
            if let Some(end) = &self.deck.end {
                window.focus(&end.focus_handle(cx));
            }
        }

        let root = root.child(self.width_probe(folded, cx));
        if self.deck.config.chrome.controls_hidden() {
            return root;
        }
        root.child(self.controls(level, window, cx))
            .child(
                composite::parent_controls(level).child(composite::parent_button(
                    rox_i18n::t!("navigation-title"),
                    window,
                    cx,
                )),
            )
    }

    /// Notes the width laid out, and redraws once when it crosses the fold.
    fn width_probe(&self, folded: bool, cx: &mut Context<Self>) -> impl IntoElement {
        let width = self.width.clone();
        let config = self.deck.config.clone();
        let weak = cx.entity().downgrade();
        canvas(
            move |bounds, window, _| {
                let now = f32::from(bounds.size.width);
                if (width.get() - now).abs() < 0.5 {
                    return;
                }
                width.set(now);
                if config.folded_at(now) != folded {
                    window.on_next_frame(move |_, cx| {
                        weak.update(cx, |_, cx| cx.notify()).ok();
                    });
                }
            },
            |_, _, _, _| {},
        )
        .absolute()
        .inset_0()
    }

    fn view_area(&mut self, window: &mut Window, cx: &mut Context<Self>) -> Div {
        let fade = self.deck.fade();
        if fade.is_some() {
            window.request_animation_frame();
        }

        let host = cx.entity_id();
        let active = self.deck.config.active;
        let layer = |ix: usize, opacity: f32, window: &mut Window, cx: &mut Context<Self>| {
            let child = self.deck.views[ix].clone();
            div()
                .absolute()
                .inset_0()
                .overflow_hidden()
                .children(crate::composition_window::outline::probe(host, ix, cx))
                .when(opacity < 1., |d| d.opacity(opacity))
                .child(composite::menu_routed_slot(
                    &child,
                    &self.tab_panel,
                    window,
                    cx,
                ))
        };

        let area = div()
            .relative()
            .flex_1()
            .min_w_0()
            .min_h_0()
            .overflow_hidden();
        match fade {
            Some((leaving, u)) => {
                let u = u * u * (3.0 - 2.0 * u);
                let out = layer(leaving, 1. - u, window, cx);
                let shown = layer(active, u, window, cx);
                area.child(out).child(shown)
            }
            None => area.child(layer(active, 1., window, cx)),
        }
    }

    /// Whether the focus sits on the strip, in the showing view or in the end slot.
    fn holds_focus(&self, window: &Window, cx: &App) -> bool {
        self.focus.contains_focused(window, cx)
            || self
                .deck
                .active()
                .into_iter()
                .chain(self.deck.end.iter())
                .any(|child| child.focus_handle(cx).contains_focused(window, cx))
    }

    fn strip(
        &mut self,
        folded: bool,
        end_icon: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let edge = self.deck.config.edge;
        let strip = if edge.rail() {
            self.rail(folded, end_icon, window, cx)
        } else {
            self.tabs(window, cx)
        };

        let strip = strip
            .track_focus(&self.focus)
            .key_context(rox_panel_kit::ui::CONTROL_CONTEXT)
            .on_key_down(cx.listener(|this, event: &KeyDownEvent, window, cx| {
                if this.on_key(event, window, cx) {
                    cx.stop_propagation();
                }
            }));

        if !settings::design_mode() {
            return strip.into_any_element();
        }
        let weak = cx.entity().downgrade();
        let state = self.state.clone();
        let workspace = self.workspace.clone();
        let host = cx.entity_id();
        div()
            .id("navigation-strip")
            .flex_none()
            .map(|d| if edge.rail() { d.h_full() } else { d.w_full() })
            .flex()
            .child(strip.context_menu(move |menu, window, cx| {
                strip_menu(
                    menu,
                    weak.clone(),
                    state.clone(),
                    workspace.clone(),
                    host,
                    window,
                    cx,
                )
            }))
            .into_any_element()
    }

    fn rail(
        &mut self,
        folded: bool,
        end_icon: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Div {
        let config = &self.deck.config;
        let edge = config.edge;
        let width = if folded {
            FOLDED_W
        } else {
            px(config.rail_width.clamp(RAIL_MIN, RAIL_MAX))
        };
        let fold = config.header.contains(&HeaderButton::Fold).then(|| {
            let weak = cx.entity().downgrade();
            let tip = if config.folded {
                rox_i18n::t!("navigation-unfold")
            } else {
                rox_i18n::t!("navigation-fold")
            };
            let icon = if edge == NavEdge::Left {
                icons::PANEL_LEFT
            } else {
                icons::PANEL_RIGHT
            };
            Button::new("navigation-fold")
                .icon(Icon::default().path(icon))
                .small()
                .ghost()
                .when_some(palette::control_edge(), |button, edge| {
                    button.border_1().border_color(edge)
                })
                .tooltip(tip)
                .on_click(move |_, _, cx| {
                    if let Some(this) = weak.upgrade() {
                        this.update(cx, |this, cx| this.toggle_fold(cx));
                    }
                })
        });
        let steps = self.step_buttons(cx);

        // The design-mode parent button floats over a left rail's top corner.
        let parent = edge == NavEdge::Left && !config.chrome.controls_hidden();

        let header = (fold.is_some() || !steps.is_empty()).then(|| {
            if folded {
                // A folded rail holds one small button across, so the buttons stack.
                return div()
                    .flex_none()
                    .py(tokens::SPACE_XS)
                    .when(parent, |d| d.pt(px(CHROME_BUTTON)))
                    .flex()
                    .flex_col()
                    .items_center()
                    .gap(px(2.))
                    .children(fold)
                    .children(steps);
            }

            let steps = div().flex().flex_row().items_center().children(steps);
            let row = div()
                .flex_none()
                .h(HEADER_H)
                .px(tokens::SPACE_XS)
                .when(parent, |d| d.pl(px(CHROME_BUTTON)))
                .flex()
                .flex_row()
                .items_center()
                .justify_between();
            if edge == NavEdge::Left {
                row.child(steps).children(fold)
            } else {
                row.children(fold).child(steps)
            }
        });

        let mut rows = self.rows();

        // A folded heading is only a line, so over an empty block it's a line over nothing.
        if folded {
            let empty: Vec<usize> = rows
                .iter()
                .filter_map(|row| match row {
                    Row::Block(at, block) if self.block_is_empty(*block, cx) => Some(*at),
                    _ => None,
                })
                .collect();
            rows = without_sections(rows, &empty);
        }

        let entries: Vec<AnyElement> = rows
            .iter()
            .map(|row| self.rail_row(row, folded, window, cx))
            .collect();
        let list = div()
            .id("navigation-entries")
            .flex_1()
            .min_h_0()
            .overflow_y_scroll()
            .track_scroll(&self.rail_scroll)
            .flex()
            .flex_col()
            .gap(px(2.))
            .p(tokens::SPACE_XS)
            .children(entries);

        let end = if end_icon {
            self.end_icon(window, cx)
        } else {
            self.end_cell(false, window, cx)
        };
        div()
            .flex_none()
            .h_full()
            .w(width)
            .flex()
            .flex_col()
            .border_color(palette::border())
            .map(|d| match edge {
                NavEdge::Right => d.border_l_1(),
                _ => d.border_r_1(),
            })
            .children(header)
            .child(list)
            .child(rox_panel_api::panel::scroll_fades(
                &self.rail_scroll,
                gpui::Axis::Vertical,
            ))
            .children(end)
    }

    fn rail_row(
        &mut self,
        row: &Row,
        folded: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        match row {
            Row::Heading(at, label, add) => {
                let at = *at;
                let body = if folded {
                    div()
                        .h(px(9.))
                        .flex()
                        .items_center()
                        .px(tokens::SPACE_SM)
                        .child(div().h(px(1.)).w_full().bg(palette::border()))
                } else {
                    div()
                        .h(px(28.))
                        .pt(tokens::SPACE_SM)
                        .px(tokens::SPACE_SM)
                        .flex()
                        .flex_row()
                        .items_end()
                        .gap(tokens::SPACE_XS)
                        .text_xs()
                        .font_weight(FontWeight::SEMIBOLD)
                        .text_color(palette::text_muted())
                        .child(
                            div()
                                .flex_1()
                                .min_w_0()
                                .truncate()
                                .child(label.to_uppercase()),
                        )
                        .children(add.map(|add| self.add_button(at, add)))
                };
                self.with_menu(("navigation-heading", at), body, EntryMenu::Heading(at), cx)
            }

            // The block answers with its heading's menu, so a right-click on a playlist reaches
            // Add View too. A pin keeps its own menu over it.
            Row::Block(at, block) => {
                let body = div().child(self.block(*block, folded, cx));
                self.with_menu(("navigation-block", *at), body, EntryMenu::Heading(*at), cx)
            }

            Row::Divider(at) => {
                let at = *at;
                let body = div()
                    .h(px(9.))
                    .flex()
                    .items_center()
                    .px(tokens::SPACE_SM)
                    .child(div().h(px(1.)).w_full().bg(palette::border()));
                self.with_menu(("navigation-divider", at), body, EntryMenu::Divider(at), cx)
            }

            Row::View(ix) => {
                let ix = *ix;
                let config = &self.deck.config;
                let view = &config.views[ix];
                let label = config.label(&view.name);
                let active = (ix == config.active).then_some((config.active_mark, config.edge));
                let count = view
                    .count
                    .filter(|_| config.counts && !folded)
                    .map(|source| self.count(source, cx));
                let icon = self.icon_of(ix, cx);
                let focused = self.cursor == Some(ix) && self.focus.is_focused(window);
                let weak = cx.entity().downgrade();

                let body = rail_entry(("navigation-view", ix), label, icon, count, active, folded)
                    .children(rox_panel_kit::ui::focus_ring(focused, tokens::RADIUS, cx))
                    .on_click(move |_, window, cx| {
                        if let Some(this) = weak.upgrade() {
                            this.update(cx, |this, cx| {
                                window.focus(&this.focus);
                                this.go(ix, window, cx);
                            });
                        }
                    });
                self.with_menu(("navigation-row", ix), body, EntryMenu::View(ix), cx)
            }

            Row::Command(at) => {
                let at = *at;
                let Some((command, label, icon)) = self.command_row(at) else {
                    return div().into_any_element();
                };
                let weak = cx.entity().downgrade();
                let body = rail_entry(("navigation-command", at), label, icon, None, None, folded)
                    .on_click(move |_, window, cx| {
                        if let Some(this) = weak.upgrade() {
                            this.update(cx, |this, cx| this.run_command(&command, window, cx));
                        }
                    });
                self.with_menu(
                    ("navigation-command-row", at),
                    body,
                    EntryMenu::Command(at),
                    cx,
                )
            }
        }
    }

    /// What a view or command tab says, in the strip's case.
    fn tab_label(&self, row: &Row) -> Option<SharedString> {
        match row {
            Row::View(ix) => Some(self.deck.config.label(&self.deck.config.views[*ix].name)),
            Row::Command(at) => self.command_row(*at).map(|(_, label, _)| label),
            _ => None,
        }
    }

    fn tabs(&mut self, window: &mut Window, cx: &mut Context<Self>) -> Div {
        let edge = self.deck.config.edge;
        let mut rows = self.rows();
        rows.retain(|row| !matches!(row, Row::Block(..)));
        let end_w = self.end_width(cx);
        let (pad_l, pad_r) = self.chrome_pad();

        // Measured in bold, the widest a tab draws, so the active one never spills, and in the
        // panel's case, which the strip's own case can't undo.
        let style = window.text_style();
        let mut font = style.font();
        font.weight = FontWeight::BOLD;
        let size = window.rem_size();
        let widths: Vec<f32> = rows
            .iter()
            .map(|row| match self.tab_label(row) {
                Some(label) => {
                    let text = match style.text_case.apply(&label) {
                        std::borrow::Cow::Borrowed(_) => label,
                        std::borrow::Cow::Owned(cased) => SharedString::from(cased),
                    };
                    let run = TextRun {
                        len: text.len(),
                        font: font.clone(),
                        color: gpui::black(),
                        background_color: None,
                        underline: None,
                        strikethrough: None,
                    };
                    let line = window.text_system().shape_line(text, size, &[run], None);
                    f32::from(line.width) + TAB_PAD * 2.
                }
                None => match row {
                    Row::Heading(_, label, _) => label.len() as f32 * 7. + TAB_PAD * 2.,
                    _ => 1.,
                },
            })
            .collect();
        let steps = self.steps_shown();
        let steps_w = if steps > 0 {
            steps as f32 * STEP_W + TAB_GAP
        } else {
            0.
        };
        let room = self.strip_len.get()
            - end_w
            - steps_w
            - f32::from(tokens::SPACE_SM) * 2.
            - pad_l
            - pad_r;
        let fit = if room > 0. {
            tabs_that_fit(&widths, TAB_GAP, room)
        } else {
            rows.len()
        };

        let shown: Vec<AnyElement> = rows
            .iter()
            .take(fit)
            .map(|row| self.tab(row, window, cx))
            .collect();
        let overflow: Vec<(Row, SharedString)> = rows
            .iter()
            .skip(fit)
            .filter_map(|row| Some((row.clone(), self.tab_label(row)?)))
            .collect();

        let more = (!overflow.is_empty()).then(|| {
            let weak = cx.entity().downgrade();
            let commands: Vec<Option<String>> = overflow
                .iter()
                .map(|(row, _)| match row {
                    Row::Command(at) => self.command_row(*at).map(|(command, ..)| command),
                    _ => None,
                })
                .collect();
            let active = self.deck.config.active;
            Button::new("navigation-more")
                .icon(Icon::default().path(icons::CHEVRON_DOWN))
                .small()
                .ghost()
                .when_some(palette::control_edge(), |button, edge| {
                    button.border_1().border_color(edge)
                })
                .tooltip(rox_i18n::t!("navigation-more"))
                .dropdown_menu(move |mut menu, _, _| {
                    for ((row, name), command) in overflow.iter().cloned().zip(commands.clone()) {
                        let weak = weak.clone();
                        let shown = matches!(row, Row::View(ix) if ix == active);
                        menu = menu.item(PopupMenuItem::new(name).checked(shown).on_click(
                            move |_, window, cx| {
                                let Some(this) = weak.upgrade() else {
                                    return;
                                };
                                this.update(cx, |this, cx| match (&row, &command) {
                                    (Row::View(ix), _) => this.go(*ix, window, cx),
                                    (_, Some(command)) => this.run_command(command, window, cx),
                                    _ => {}
                                });
                            },
                        ));
                    }
                    menu
                })
        });

        let len = self.strip_len.clone();
        let weak = cx.entity().downgrade();
        let probe = canvas(
            move |bounds, window, _| {
                let now = f32::from(bounds.size.width);
                if (len.get() - now).abs() >= 0.5 {
                    len.set(now);
                    window.on_next_frame(move |_, cx| {
                        weak.update(cx, |_, cx| cx.notify()).ok();
                    });
                }
            },
            |_, _, _, _| {},
        )
        .absolute()
        .inset_0();

        let end = self.end_cell(true, window, cx);
        let steps = self.step_buttons(cx);
        div()
            .relative()
            .flex_none()
            .w_full()
            .h(TAB_H)
            .pl(tokens::SPACE_SM + px(pad_l))
            .pr(tokens::SPACE_SM + px(pad_r))
            .flex()
            .flex_row()
            .items_center()
            .border_color(palette::border())
            .map(|d| match edge {
                NavEdge::Bottom => d.border_t_1(),
                _ => d.border_b_1(),
            })
            .child(probe)
            .when(!steps.is_empty(), |d| {
                d.child(
                    div()
                        .flex_none()
                        .mr(px(TAB_GAP))
                        .flex()
                        .flex_row()
                        .items_center()
                        .children(steps),
                )
            })
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .h_full()
                    .flex()
                    .flex_row()
                    .items_center()
                    .gap(px(TAB_GAP))
                    .overflow_hidden()
                    .children(shown),
            )
            .children(more)
            .children(end)
    }

    fn tab(&mut self, row: &Row, window: &mut Window, cx: &mut Context<Self>) -> AnyElement {
        match row {
            Row::Block(..) => div().into_any_element(),

            Row::Heading(at, label, _) => {
                let body = div()
                    .flex_none()
                    .px(px(TAB_PAD))
                    .text_xs()
                    .font_weight(FontWeight::SEMIBOLD)
                    .text_color(palette::text_muted())
                    .child(label.to_uppercase());
                self.with_menu(
                    ("navigation-heading", *at),
                    body,
                    EntryMenu::Heading(*at),
                    cx,
                )
            }

            Row::Divider(at) => {
                let body = div().flex_none().w(px(1.)).h(px(18.)).bg(palette::border());
                self.with_menu(
                    ("navigation-divider", *at),
                    body,
                    EntryMenu::Divider(*at),
                    cx,
                )
            }

            Row::View(ix) => {
                let ix = *ix;
                let config = &self.deck.config;
                let label = config.label(&config.views[ix].name);
                let active = ix == config.active;
                let mark = config.active_mark;
                let focused = self.cursor == Some(ix) && self.focus.is_focused(window);
                let weak = cx.entity().downgrade();
                let body = div()
                    .id(("navigation-view", ix))
                    .relative()
                    .flex_none()
                    .h(px(30.))
                    .px(px(TAB_PAD))
                    .flex()
                    .items_center()
                    .rounded(tokens::RADIUS)
                    .cursor_pointer()
                    .text_base()
                    .whitespace_nowrap()
                    .text_color(if active {
                        palette::text_bright()
                    } else {
                        palette::text_muted()
                    })
                    .hover(|d| d.text_color(palette::text_bright()))
                    .when(active, |d| d.font_weight(FontWeight::BOLD))
                    .when(active && mark == ActiveMark::Pill, |d| {
                        d.bg(palette::alpha(palette::accent(), 0x2e))
                    })
                    .when(active && mark == ActiveMark::Bar, |d| {
                        d.child(
                            div()
                                .absolute()
                                .left(px(TAB_PAD))
                                .right(px(TAB_PAD))
                                .h(BAR_W)
                                .rounded_full()
                                .bg(palette::accent())
                                .map(|d| {
                                    if self.deck.config.edge == NavEdge::Bottom {
                                        d.top_0()
                                    } else {
                                        d.bottom_0()
                                    }
                                }),
                        )
                    })
                    .child(label)
                    .children(rox_panel_kit::ui::focus_ring(focused, tokens::RADIUS, cx))
                    .on_click(move |_, window, cx| {
                        if let Some(this) = weak.upgrade() {
                            this.update(cx, |this, cx| {
                                window.focus(&this.focus);
                                this.go(ix, window, cx);
                            });
                        }
                    });
                self.with_menu(("navigation-row", ix), body, EntryMenu::View(ix), cx)
            }

            Row::Command(at) => {
                let at = *at;
                let Some((command, label, _)) = self.command_row(at) else {
                    return div().into_any_element();
                };
                let weak = cx.entity().downgrade();
                let body = div()
                    .id(("navigation-command", at))
                    .flex_none()
                    .h(px(30.))
                    .px(px(TAB_PAD))
                    .flex()
                    .items_center()
                    .rounded(tokens::RADIUS)
                    .cursor_pointer()
                    .text_base()
                    .whitespace_nowrap()
                    .text_color(palette::text_muted())
                    .hover(|d| d.text_color(palette::text_bright()))
                    .child(label)
                    .on_click(move |_, window, cx| {
                        if let Some(this) = weak.upgrade() {
                            this.update(cx, |this, cx| this.run_command(&command, window, cx));
                        }
                    });
                self.with_menu(
                    ("navigation-command-row", at),
                    body,
                    EntryMenu::Command(at),
                    cx,
                )
            }
        }
    }

    /// Room a top tab strip leaves at each end for the design-mode buttons drawn over it, so they
    /// don't cover the first tab or the end slot.
    fn chrome_pad(&self) -> (f32, f32) {
        let config = &self.deck.config;
        if config.edge != NavEdge::Top
            || !settings::design_mode()
            || config.chrome.controls_hidden()
        {
            return (0., 0.);
        }

        let buttons =
            1 + usize::from(self.deck.end.is_some()) + usize::from(!self.deck.views.is_empty());
        (CHROME_BUTTON, buttons as f32 * CHROME_BUTTON)
    }

    /// The end slot's width in a tab strip, or its height on a rail.
    fn end_width(&self, cx: &App) -> f32 {
        let Some(end) = &self.deck.end else {
            return 0.;
        };
        let min = end.min_size(cx);
        let along = if self.deck.config.edge.rail() {
            min.height
        } else {
            min.width
        };
        f32::from(self.deck.config.end_extent(along))
    }

    fn steps_shown(&self) -> usize {
        let header = &self.deck.config.header;
        usize::from(header.contains(&HeaderButton::Back))
            + usize::from(header.contains(&HeaderButton::Forward))
    }

    /// Back and forward, the ones the author put in the header, each greyed while its way is
    /// empty.
    fn step_buttons(&self, cx: &mut Context<Self>) -> Vec<AnyElement> {
        let header = &self.deck.config.header;
        let history = &self.deck.history;
        let wanted = [
            (true, HeaderButton::Back, history.can_back()),
            (false, HeaderButton::Forward, history.can_forward()),
        ];

        wanted
            .into_iter()
            .filter(|(_, button, _)| header.contains(button))
            .map(|(back, _, open)| {
                let (id, icon, tip) = if back {
                    (
                        "navigation-back",
                        icons::CHEVRON_LEFT,
                        rox_i18n::t!("navigation-back"),
                    )
                } else {
                    (
                        "navigation-forward",
                        icons::CHEVRON_RIGHT,
                        rox_i18n::t!("navigation-forward"),
                    )
                };
                let weak = cx.entity().downgrade();
                Button::new(id)
                    .icon(Icon::default().path(icon))
                    .small()
                    .ghost()
                    .when_some(palette::control_edge(), |button, edge| {
                        button.border_1().border_color(edge)
                    })
                    .tooltip(tip)
                    .disabled(!open)
                    .on_click(move |_, window, cx| {
                        if let Some(this) = weak.upgrade() {
                            this.update(cx, |this, cx| this.step_history(back, window, cx));
                        }
                    })
                    .into_any_element()
            })
            .collect()
    }

    /// The end slot on a folded rail: its panel's catalogue icon as one more square entry, its
    /// name in the tooltip.
    fn end_icon(&mut self, window: &mut Window, cx: &mut Context<Self>) -> Option<Div> {
        let end = self.deck.end.clone()?;
        let icon =
            catalog::def_for(end.panel_name(cx)).map_or(icons::SQUARE_DASHED, |def| def.icon);
        let name = SharedString::from(composite::child_name(&end, cx));
        let at = self.end_at.clone();
        let weak = cx.entity().downgrade();

        let entry = div()
            .id("navigation-end-icon")
            .relative()
            .flex_none()
            .h(FOLDED_W - px(8.))
            .flex()
            .items_center()
            .justify_center()
            .rounded(tokens::RADIUS)
            .cursor_pointer()
            .hover(|d| d.bg(palette::bg_control_hover()))
            .when(self.end_flyout, |d| d.bg(palette::bg_control_hover()))
            .child(
                svg()
                    .path(icon)
                    .size(px(16.))
                    .flex_none()
                    .text_color(palette::text()),
            )
            .child(
                canvas(move |bounds, _, _| at.set(Some(bounds)), |_, _, _, _| {})
                    .absolute()
                    .inset_0(),
            )
            .tooltip(move |window, cx| Tooltip::new(name.clone()).build(window, cx))
            .on_click(move |_, _, cx| {
                if let Some(this) = weak.upgrade() {
                    this.update(cx, |this, cx| this.open_end(cx));
                }
            });

        let flyout = self.end_flyout.then(|| self.flyout(end, window, cx));
        Some(
            div()
                .flex_none()
                .w_full()
                .p(tokens::SPACE_XS)
                .border_t_1()
                .border_color(palette::border())
                .child(entry)
                .children(flyout),
        )
    }

    fn open_end(&mut self, cx: &mut Context<Self>) {
        match self.deck.config.end_click(self.width.get()) {
            EndClick::Unfold => {
                self.edit(cx, |config| config.folded = false);
                self.focus_end = true;
            }

            EndClick::Float => {
                self.end_flyout = !self.end_flyout;
                self.focus_end = self.end_flyout;
                cx.notify();
            }
        }
    }

    fn close_end(&mut self, cx: &mut Context<Self>) {
        self.end_flyout = false;
        self.focus_end = false;
        cx.notify();
    }

    /// The end slot's panel floating beside a rail folded by width, as wide as the unfolded rail
    /// and as tall as the end slot. A press outside it or Escape puts it away.
    fn flyout(
        &mut self,
        end: Arc<dyn PanelView>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let config = &self.deck.config;
        let width = px(config.rail_width.clamp(RAIL_MIN, RAIL_MAX));
        let height = px(self.end_width(cx));
        let entry = self.end_at.get().unwrap_or_default();
        let (spot, corner) = if config.edge == NavEdge::Right {
            (
                point(entry.left() - FLYOUT_GAP, entry.bottom()),
                Corner::BottomRight,
            )
        } else {
            (
                point(entry.right() + FLYOUT_GAP, entry.bottom()),
                Corner::BottomLeft,
            )
        };
        let ix = self.deck.views.len();
        let host = cx.entity_id();

        let panel = div()
            .id("navigation-end-flyout")
            .relative()
            .w(width)
            .h(height)
            .overflow_hidden()
            .bg(palette::bg_root())
            .border_1()
            .border_color(palette::border())
            .rounded(tokens::RADIUS)
            .shadow_md()
            .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
            .on_mouse_down(MouseButton::Right, |_, _, cx| cx.stop_propagation())
            .on_key_down(cx.listener(|this, event: &KeyDownEvent, _, cx| {
                if event.keystroke.key == "escape" {
                    this.close_end(cx);
                    cx.stop_propagation();
                }
            }))
            // A text field takes Escape as an action and never lets the key through, so the
            // flyout hears the action on its way down and lets the field have it too.
            .capture_action(cx.listener(|this, _: &input::Escape, _, cx| this.close_end(cx)))
            .children(crate::composition_window::outline::probe(host, ix, cx))
            .child(composite::menu_routed_slot(
                &end,
                &self.tab_panel,
                window,
                cx,
            ));

        // The layer takes the press that puts the panel away: a press-out listener doesn't
        // reliably reach through a deferred draw.
        let size = window.viewport_size();
        deferred(
            anchored().position(point(px(0.), px(0.))).child(
                div()
                    .w(size.width)
                    .h(size.height)
                    .occlude()
                    .on_mouse_down(
                        MouseButton::Left,
                        cx.listener(|this, _, _, cx| this.close_end(cx)),
                    )
                    .on_mouse_down(
                        MouseButton::Right,
                        cx.listener(|this, _, _, cx| this.close_end(cx)),
                    )
                    .child(
                        anchored()
                            .position(spot)
                            .anchor(corner)
                            .snap_to_window_with_margin(px(8.))
                            .child(panel),
                    ),
            ),
        )
        .with_priority(1)
        .into_any_element()
    }

    fn end_cell(&mut self, tabs: bool, window: &mut Window, cx: &mut Context<Self>) -> Option<Div> {
        let end = self.deck.end.clone()?;
        let extent = px(self.end_width(cx));
        let ix = self.deck.views.len();
        Some(
            div()
                .relative()
                .flex_none()
                .overflow_hidden()
                .map(|d| {
                    if tabs {
                        d.h_full().w(extent)
                    } else {
                        d.w_full()
                            .h(extent)
                            .border_t_1()
                            .border_color(palette::border())
                    }
                })
                .children(crate::composition_window::outline::probe(
                    cx.entity_id(),
                    ix,
                    cx,
                ))
                .child(composite::menu_routed_slot(
                    &end,
                    &self.tab_panel,
                    window,
                    cx,
                )),
        )
    }

    /// A strip row with its own menu in design mode, so a right-click on it reaches that menu
    /// and one on the strip around it reaches the strip's.
    fn with_menu(
        &self,
        id: (&'static str, usize),
        body: impl IntoElement + ParentElement + Styled + 'static,
        which: EntryMenu,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        if !settings::design_mode() {
            return body.into_any_element();
        }

        let weak = cx.entity().downgrade();
        let state = self.state.clone();
        let workspace = self.workspace.clone();
        let host = cx.entity_id();
        div()
            .id(id)
            .flex_none()
            .child(body.context_menu(move |menu, window, cx| {
                entry_menu(
                    menu,
                    which,
                    weak.clone(),
                    state.clone(),
                    workspace.clone(),
                    host,
                    window,
                    cx,
                )
            }))
            .into_any_element()
    }

    fn controls(&mut self, level: usize, window: &mut Window, cx: &mut Context<Self>) -> Div {
        let add_weak = cx.entity().downgrade();
        let host = cx.entity_id();
        let add = Button::new("navigation-add")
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
                                this.update(cx, |this, cx| this.add(panel, None, window, cx));
                            }
                        },
                    )
                }
            });
        let tip = SharedString::from(format!("navigation-add-tip-{host}"));
        let add = rox_panel_kit::menu_tip(tip, rox_i18n::t!("navigation-add"), add, window, cx);

        let active = self.deck.config.active;
        let mut view = None;
        if let Some(child) = self.deck.active().cloned() {
            view = Some(
                composite::slot_button(
                    ("navigation-slot", active),
                    child,
                    None,
                    self.state.clone(),
                    self.workspace.clone(),
                    move |this: &mut Self, panel, cx| this.replace_view(active, panel, cx),
                    |menu, _| menu,
                    window,
                    cx,
                )
                .into_any_element(),
            );
        }
        let mut end = None;
        if let Some(child) = self.deck.end.clone() {
            end = Some(
                composite::slot_button(
                    ("navigation-end", 0),
                    child,
                    Some("navigation-slot-end"),
                    self.state.clone(),
                    self.workspace.clone(),
                    |this: &mut Self, panel, cx| this.set_end(Some(panel), cx),
                    |menu, _| menu,
                    window,
                    cx,
                )
                .into_any_element(),
            );
        }
        composite::corner_controls(level)
            .child(add)
            .children(end)
            .children(view)
    }

    fn fields(&mut self, window: &mut Window, cx: &mut Context<Self>) -> Vec<Entity<InputState>> {
        let config = &self.deck.config;
        let wanted: Vec<Field> = config
            .views
            .iter()
            .map(|view| Field::View(view.name.clone()))
            .chain(
                config
                    .strip
                    .iter()
                    .enumerate()
                    .filter_map(|(at, entry)| match entry {
                        StripEntry::Heading { heading, .. } => {
                            Some(Field::Heading(at, heading.clone()))
                        }
                        StripEntry::Command { command, name, .. } => Some(Field::Command(
                            at,
                            name.clone().unwrap_or_else(|| {
                                crate::keymap::action_label(command).to_string()
                            }),
                        )),
                        _ => None,
                    }),
            )
            .collect();
        if let Some(fields) = &self.fields
            && fields.window == window.window_handle()
            && fields.made_for == wanted
        {
            return fields.inputs.clone();
        }

        let mut inputs = Vec::new();
        let mut events = Vec::new();
        for field in &wanted {
            let field = field.clone();
            let value = match &field {
                Field::View(name) | Field::Heading(_, name) | Field::Command(_, name) => {
                    name.clone()
                }
            };
            let input = cx.new(|cx| InputState::new(window, cx).default_value(value));
            events.push(cx.subscribe(
                &input,
                move |this: &mut Self, input, event: &InputEvent, cx| {
                    if !matches!(event, InputEvent::Blur | InputEvent::PressEnter { .. }) {
                        return;
                    }
                    let typed = input.read(cx).value().trim().to_string();
                    this.commit_field(&field, typed, cx);
                },
            ));
            inputs.push(input);
        }

        self.fields = Some(Fields {
            window: window.window_handle(),
            made_for: wanted,
            inputs: inputs.clone(),
            _events: events,
        });
        inputs
    }

    fn commit_field(&mut self, field: &Field, typed: String, cx: &mut Context<Self>) {
        match field {
            Field::View(name) => {
                let Some(ix) = self.deck.config.view_index(name) else {
                    return;
                };
                if typed == *name {
                    return;
                }
                let mut renamed = false;
                self.edit(cx, |config| {
                    renamed = config.rename_view(ix, &typed);
                });
                if renamed {
                    self.deck.history.rename(name, &typed);
                }
            }

            Field::Heading(at, label) => {
                if typed == *label || typed.is_empty() {
                    return;
                }
                let at = *at;
                self.edit(cx, |config| {
                    if let Some(StripEntry::Heading { heading, .. }) = config.strip.get_mut(at) {
                        *heading = typed;
                    }
                });
            }

            Field::Command(at, label) => {
                if typed == *label {
                    return;
                }
                let at = *at;
                self.edit(cx, |config| {
                    if let Some(StripEntry::Command { command, name, .. }) =
                        config.strip.get_mut(at)
                    {
                        // Cleared, or set back to the command's own label, it follows the label
                        // again, which changes with the language.
                        let own = crate::keymap::action_label(command);
                        *name = (!typed.is_empty() && typed != own.as_ref()).then_some(typed);
                    }
                });
            }
        }
        // The fields rebuild from the new names on the next page draw.
        self.fields = None;
    }

    fn views_section(&mut self, q: &Query, window: &mut Window, cx: &mut Context<Self>) -> Section {
        let inputs = self.fields(window, cx);
        let config = self.deck.config.clone();

        // fields() lists the views first, then each heading and command in strip order.
        let mut extra_inputs = inputs.iter().skip(config.views.len());
        let mut lines = Vec::new();
        for (at, entry) in config.strip.iter().enumerate() {
            match entry {
                StripEntry::View { view } => lines.extend(config.view_index(view).map(Line::View)),

                StripEntry::Heading { block, add, .. } => {
                    if let Some(input) = extra_inputs.next() {
                        lines.push(Line::Heading(at, input.clone(), *block, *add));
                    }
                }

                StripEntry::Command { command, .. } => {
                    let Some(input) = extra_inputs.next() else {
                        continue;
                    };
                    if let Some((_, _, icon)) = self.command_row(at) {
                        lines.push(Line::Command(at, input.clone(), command.clone(), icon));
                    }
                }

                StripEntry::Divider { .. } => lines.push(Line::Divider),
            }
        }
        // A view off the strip has no place in its order, so it goes last.
        lines.extend(
            config
                .views
                .iter()
                .enumerate()
                .filter(|(_, view)| !view.strip)
                .map(|(ix, _)| Line::View(ix)),
        );

        let mut keywords: Vec<String> = ["view", "icon", "count", "strip", "heading", "command"]
            .into_iter()
            .map(str::to_string)
            .collect();
        let mut rows: Vec<AnyElement> = vec![views_header().into_any_element()];
        for line in lines {
            let row = match line {
                Line::View(ix) => {
                    let kind = self
                        .deck
                        .views
                        .get(ix)
                        .map(|child| composite::kind_label(child.panel_name(cx)))
                        .unwrap_or_default();
                    keywords.push(config.views[ix].name.to_lowercase());
                    keywords.push(kind.to_lowercase());
                    self.view_line(ix, inputs[ix].clone(), kind.into(), cx)
                        .into_any_element()
                }

                Line::Heading(at, input, block, add) => {
                    heading_line(at, input, block, add, cx).into_any_element()
                }

                Line::Command(at, input, command, icon) => {
                    let kind = rox_i18n::t!(
                        "navigation-kind-command",
                        command = crate::keymap::action_label(&command).to_string()
                    );
                    let picker = compact_icon_picker(
                        "navigation-command-icon",
                        icon,
                        None,
                        ICON_COL_W,
                        move |this: &mut Self, path: SharedString, cx| {
                            this.edit(cx, |config| {
                                if let Some(StripEntry::Command { icon, .. }) =
                                    config.strip.get_mut(at)
                                {
                                    *icon = Some(path.to_string());
                                }
                            });
                        },
                        cx,
                    );
                    views_row(("navigation-command-line", at), &input, kind)
                        .child(row_cell(ICON_COL_W).child(picker))
                        .child(cell(SHOWS_COL_W))
                        .child(cell(STRIP_COL_W))
                        .into_any_element()
                }

                Line::Divider => div()
                    .h(px(9.))
                    .flex()
                    .items_center()
                    .child(div().h(px(1.)).w_full().bg(palette::border()))
                    .into_any_element(),
            };
            rows.push(row);
        }

        let intro = div()
            .text_xs()
            .text_color(palette::text_muted())
            .child(rox_i18n::t!("navigation-views-intro"));
        let table = div()
            .flex()
            .flex_col()
            .gap(tokens::SPACE_SM)
            .child(intro)
            .child(div().flex().flex_col().children(rows));
        let keywords: Vec<&str> = keywords.iter().map(String::as_str).collect();

        Section::new(
            q,
            icons::PANEL_LEFT,
            rox_i18n::t!("navigation-section-views"),
            None,
            |rows| rows.custom(&keywords, || table.into_any_element()),
        )
        .named("navigation-views")
    }

    /// A view's row on the Views page: its name, icon, count, and whether it's on the strip.
    fn view_line(
        &self,
        ix: usize,
        input: Entity<InputState>,
        kind: SharedString,
        cx: &mut Context<Self>,
    ) -> gpui::Stateful<Div> {
        let view = &self.deck.config.views[ix];
        let own = self.own_icon(ix, cx);
        let current = match (&own, view.icon.as_deref()) {
            (Some(own), Some(saved)) if own.value == saved => saved.to_string(),
            (Some(own), None) => own.value.to_string(),
            _ => self.icon_of(ix, cx).to_string(),
        };

        let glyphs = compact_icon_picker(
            "navigation-view-icon",
            &current,
            own,
            ICON_COL_W,
            move |this: &mut Self, path: SharedString, cx| {
                this.edit(cx, |config| {
                    if let Some(view) = config.views.get_mut(ix) {
                        view.icon = Some(path.to_string());
                    }
                });
            },
            cx,
        );
        let count = picker(
            "navigation-view-count",
            view.count,
            count_options(),
            false,
            move |this: &mut Self, count, cx| {
                this.edit(cx, |config| {
                    if let Some(view) = config.views.get_mut(ix) {
                        view.count = count;
                    }
                });
            },
            cx,
        );
        let shown = panel::toggle(
            view.strip,
            move |this: &mut Self, on, cx| {
                this.edit(cx, |config| config.set_on_strip(ix, on));
            },
            cx,
        );

        views_row(("navigation-view-line", ix), &input, kind)
            .child(row_cell(ICON_COL_W).child(glyphs))
            .child(row_cell(SHOWS_COL_W).child(count))
            .child(row_cell(STRIP_COL_W).child(shown))
    }
}

const ICON_COL_W: Pixels = px(48.);
const SHOWS_COL_W: Pixels = px(104.);
const STRIP_COL_W: Pixels = px(56.);

/// A small `Input`.
const FIELD_H: Pixels = px(24.);

/// An entry on the Views page, in strip order.
enum Line {
    View(usize),
    Heading(usize, Entity<InputState>, Option<Block>, Option<AddAction>),
    Command(usize, Entity<InputState>, String, &'static str),
    Divider,
}

fn cell(width: Pixels) -> Div {
    div().w(width).flex_none().flex().items_center()
}

/// A cell as tall as the name field, so its control is level with the field and not with the kind
/// under it.
fn row_cell(width: Pixels) -> Div {
    cell(width).h(FIELD_H)
}

fn views_header() -> Div {
    let shows = div()
        .id("navigation-col-shows")
        .child(rox_i18n::t!("navigation-col-shows"))
        .tooltip(|window, cx| {
            Tooltip::new(rox_i18n::t!("navigation-col-shows-tip")).build(window, cx)
        });
    div()
        .flex()
        .flex_row()
        .items_center()
        .gap(tokens::SPACE_MD)
        .pb(tokens::SPACE_XS)
        .border_b_1()
        .border_color(palette::border())
        .text_xs()
        .text_color(palette::text_muted())
        .child(
            div()
                .flex_1()
                .min_w_0()
                .child(rox_i18n::t!("navigation-col-name")),
        )
        .child(cell(ICON_COL_W).child(rox_i18n::t!("navigation-col-icon")))
        .child(cell(SHOWS_COL_W).child(shows))
        .child(cell(STRIP_COL_W).child(rox_i18n::t!("navigation-col-strip")))
}

/// A row's name field over its kind, the cells to its right added by the caller.
fn views_row(
    id: (&'static str, usize),
    input: &Entity<InputState>,
    kind: SharedString,
) -> gpui::Stateful<Div> {
    div()
        .id(id)
        .flex()
        .flex_row()
        .items_start()
        .gap(tokens::SPACE_MD)
        .py(tokens::SPACE_XS)
        .border_b_1()
        .border_color(palette::alpha(palette::border(), 0x80))
        .child(
            div()
                .flex_1()
                .min_w_0()
                .flex()
                .flex_col()
                .gap(px(2.))
                .child(Input::new(input).small().w_full())
                .child(
                    div()
                        .text_xs()
                        .text_color(palette::text_dim())
                        .truncate()
                        .child(kind),
                ),
        )
}

/// A heading's row: its name, the + it can carry in the icon column, and the list under it.
fn heading_line(
    at: usize,
    input: Entity<InputState>,
    block: Option<Block>,
    add: Option<AddAction>,
    cx: &mut Context<NavigationPanel>,
) -> gpui::Stateful<Div> {
    let weak = cx.entity().downgrade();
    let plus = Button::new(("navigation-heading-plus", at))
        .icon(Icon::default().path(icons::PLUS))
        .small()
        .ghost()
        .selected(add.is_some())
        .tooltip(rox_i18n::t!("navigation-heading-plus"))
        .on_click(move |_, _, cx| {
            if let Some(this) = weak.upgrade() {
                this.update(cx, |this, cx| {
                    this.edit(cx, |config| {
                        if let Some(StripEntry::Heading { add, .. }) = config.strip.get_mut(at) {
                            *add = match add {
                                Some(_) => None,
                                None => Some(AddAction::Playlist),
                            };
                        }
                    });
                });
            }
        });
    let list = picker(
        "navigation-heading-block",
        block,
        block_options(),
        false,
        move |this: &mut NavigationPanel, block, cx| {
            this.edit(cx, |config| {
                if let Some(StripEntry::Heading { block: kept, .. }) = config.strip.get_mut(at) {
                    *kept = block;
                }
            });
        },
        cx,
    );

    views_row(
        ("navigation-heading-line", at),
        &input,
        rox_i18n::t!("navigation-heading"),
    )
    .child(row_cell(ICON_COL_W).child(plus))
    .child(row_cell(SHOWS_COL_W).child(list))
    .child(cell(STRIP_COL_W))
}

fn block_options() -> Vec<(Option<Block>, SharedString)> {
    vec![
        (None, rox_i18n::t!("navigation-count-none")),
        (Some(Block::Pins), Block::Pins.title()),
        (Some(Block::Playlists), Block::Playlists.title()),
    ]
}

fn count_options() -> Vec<(Option<CountSource>, SharedString)> {
    vec![
        (None, rox_i18n::t!("navigation-count-none")),
        (
            Some(CountSource::Tracks),
            rox_i18n::t!("navigation-count-tracks"),
        ),
        (
            Some(CountSource::Albums),
            rox_i18n::t!("navigation-count-albums"),
        ),
        (
            Some(CountSource::Artists),
            rox_i18n::t!("navigation-count-artists"),
        ),
        (
            Some(CountSource::Genres),
            rox_i18n::t!("navigation-count-genres"),
        ),
        (
            Some(CountSource::Playlists),
            rox_i18n::t!("navigation-count-playlists"),
        ),
    ]
}

#[derive(Clone, Copy)]
enum EntryMenu {
    View(usize),
    Heading(usize),
    Divider(usize),
    Command(usize),
}

/// The Add View submenu: the corner +'s picks, the new view going where one added from strip
/// entry `after` goes, or to the strip's end.
fn add_view_item(
    weak: WeakEntity<NavigationPanel>,
    state: AppState,
    workspace: WeakEntity<Workspace>,
    host: EntityId,
    after: Option<usize>,
    window: &mut Window,
    cx: &mut Context<PopupMenu>,
) -> PopupMenuItem {
    let picker = PopupMenu::build(window, cx, move |menu, window, cx| {
        let weak = weak.clone();
        composite::pick_items(
            menu,
            state.clone(),
            workspace.clone(),
            host,
            window,
            cx,
            move |panel, window, cx| {
                if let Some(this) = weak.upgrade() {
                    this.update(cx, |this, cx| this.add(panel, after, window, cx));
                }
            },
        )
    });
    PopupMenuItem::submenu(rox_i18n::t!("navigation-add"), picker)
        .icon(Icon::default().path(icons::PLUS))
}

/// The rows a strip entry's right-click offers in design mode.
#[allow(clippy::too_many_arguments)]
fn entry_menu(
    menu: PopupMenu,
    which: EntryMenu,
    weak: WeakEntity<NavigationPanel>,
    state: AppState,
    workspace: WeakEntity<Workspace>,
    host: EntityId,
    window: &mut Window,
    cx: &mut Context<PopupMenu>,
) -> PopupMenu {
    let Some(this) = weak.upgrade() else {
        return menu;
    };
    let config = this.read(cx).deck.config.clone();
    let at = match which {
        EntryMenu::View(ix) => config
            .strip
            .iter()
            .position(|entry| entry.names(&config.views[ix].name)),
        EntryMenu::Heading(at) | EntryMenu::Divider(at) | EntryMenu::Command(at) => Some(at),
    };

    let edit = |weak: &WeakEntity<NavigationPanel>, f: Rc<dyn Fn(&mut NavigationConfig)>| {
        let weak = weak.clone();
        move |_: &gpui::ClickEvent, _: &mut Window, cx: &mut App| {
            if let Some(this) = weak.upgrade() {
                this.update(cx, |this, cx| this.edit(cx, |config| f(config)));
            }
        }
    };
    let open_views = {
        let weak = weak.clone();
        move |_: &gpui::ClickEvent, _: &mut Window, cx: &mut App| {
            if let Some(this) = weak.upgrade() {
                panel_settings::open_section(this, "navigation-views", cx);
            }
        }
    };

    let label = match which {
        EntryMenu::View(ix) => SharedString::from(config.views[ix].name.clone()),
        EntryMenu::Heading(_) => rox_i18n::t!("navigation-heading"),
        EntryMenu::Divider(_) => rox_i18n::t!("navigation-divider"),
        EntryMenu::Command(at) => match config.strip.get(at) {
            Some(StripEntry::Command { command, .. }) => crate::keymap::action_label(command),
            _ => rox_i18n::t!("navigation-command"),
        },
    };
    let add = add_view_item(
        weak.clone(),
        state.clone(),
        workspace.clone(),
        host,
        at,
        window,
        cx,
    );
    let menu = menu.label(label).item(add).separator();

    let mut menu = match which {
        EntryMenu::View(ix) => {
            let mut menu = menu
                .item(
                    PopupMenuItem::new(rox_i18n::t!("navigation-entry-rename"))
                        .icon(Icon::default().path(icons::PENCIL))
                        .on_click(open_views.clone()),
                )
                .item(
                    PopupMenuItem::new(rox_i18n::t!("navigation-entry-icon"))
                        .icon(Icon::default().path(icons::IMAGE))
                        .on_click(open_views),
                );
            let current = config.views[ix].count;
            let counts = PopupMenu::build(window, cx, {
                let weak = weak.clone();
                move |mut menu, _, _| {
                    for (source, label) in count_options() {
                        let set: Rc<dyn Fn(&mut NavigationConfig)> = Rc::new(move |config| {
                            if let Some(view) = config.views.get_mut(ix) {
                                view.count = source;
                            }
                        });
                        menu = menu.item(
                            PopupMenuItem::new(label)
                                .checked(source == current)
                                .on_click(edit(&weak, set)),
                        );
                    }
                    menu
                }
            });
            menu = menu.item(
                PopupMenuItem::submenu(rox_i18n::t!("navigation-entry-count"), counts)
                    .icon(Icon::default().path(icons::HASH)),
            );
            menu
        }

        EntryMenu::Divider(_) => menu,

        EntryMenu::Heading(_) | EntryMenu::Command(_) => menu.item(
            PopupMenuItem::new(rox_i18n::t!("navigation-entry-rename"))
                .icon(Icon::default().path(icons::PENCIL))
                .on_click(open_views),
        ),
    };

    if let Some(at) = at {
        let up: Rc<dyn Fn(&mut NavigationConfig)> =
            Rc::new(move |config| config.move_entry(at, true));
        let down: Rc<dyn Fn(&mut NavigationConfig)> =
            Rc::new(move |config| config.move_entry(at, false));
        menu = menu
            .separator()
            .item(
                PopupMenuItem::new(rox_i18n::t!("navigation-entry-move-up"))
                    .icon(Icon::default().path(icons::ARROW_UP))
                    .disabled(at == 0)
                    .on_click(edit(&weak, up)),
            )
            .item(
                PopupMenuItem::new(rox_i18n::t!("navigation-entry-move-down"))
                    .icon(Icon::default().path(icons::ARROW_DOWN))
                    .disabled(at + 1 >= config.strip.len())
                    .on_click(edit(&weak, down)),
            );
    }

    match which {
        EntryMenu::View(ix) => {
            let hide: Rc<dyn Fn(&mut NavigationConfig)> =
                Rc::new(move |config| config.set_on_strip(ix, false));
            let removing = weak.clone();
            let settings_child = this.read(cx).deck.views.get(ix).cloned();
            let menu = menu
                .item(
                    PopupMenuItem::new(rox_i18n::t!("navigation-entry-hide"))
                        .icon(Icon::default().path(icons::EYE_OFF))
                        .on_click(edit(&weak, hide)),
                )
                .separator();
            let menu = match settings_child {
                Some(child) => {
                    let picked = weak.clone();
                    let replace = PopupMenu::build(window, cx, move |menu, window, cx| {
                        let picked = picked.clone();
                        composite::pick_items(
                            menu,
                            state.clone(),
                            workspace.clone(),
                            host,
                            window,
                            cx,
                            move |panel, _, cx| {
                                if let Some(this) = picked.upgrade() {
                                    this.update(cx, |this, cx| this.replace_view(ix, panel, cx));
                                }
                            },
                        )
                    });
                    menu.item(
                        PopupMenuItem::submenu(rox_i18n::t!("composite-replace"), replace)
                            .icon(Icon::default().path(icons::REFRESH_CW)),
                    )
                    .item(
                        PopupMenuItem::new(rox_i18n::t!("panel-settings"))
                            .icon(Icon::default().path(icons::SETTINGS))
                            .on_click(move |_, _, cx| {
                                crate::panel_settings::open_for_view(&child, cx);
                            }),
                    )
                }
                None => menu,
            };
            menu.item(
                PopupMenuItem::new(rox_i18n::t!("navigation-entry-remove"))
                    .icon(Icon::default().path(icons::CLOSE))
                    .on_click(move |_, window, cx| {
                        if let Some(this) = removing.upgrade() {
                            this.update(cx, |this, cx| this.remove_view(ix, window, cx));
                        }
                    }),
            )
        }

        EntryMenu::Heading(at) | EntryMenu::Divider(at) | EntryMenu::Command(at) => {
            let drop: Rc<dyn Fn(&mut NavigationConfig)> = Rc::new(move |config| {
                if at < config.strip.len() {
                    config.strip.remove(at);
                }
            });
            menu.separator().item(
                PopupMenuItem::new(rox_i18n::t!("navigation-entry-remove"))
                    .icon(Icon::default().path(icons::CLOSE))
                    .on_click(edit(&weak, drop)),
            )
        }
    }
}

/// What a right-click on the strip's free space offers in design mode.
fn strip_menu(
    menu: PopupMenu,
    weak: WeakEntity<NavigationPanel>,
    state: AppState,
    workspace: WeakEntity<Workspace>,
    host: EntityId,
    window: &mut Window,
    cx: &mut Context<PopupMenu>,
) -> PopupMenu {
    let Some(this) = weak.upgrade() else {
        return menu;
    };
    let (hidden, has_end, absent) = {
        let this = this.read(cx);
        let absent: Vec<Block> = [Block::Pins, Block::Playlists]
            .into_iter()
            .filter(|block| !this.deck.config.has_block(*block))
            .collect();
        let hidden: Vec<(usize, String)> = this
            .deck
            .config
            .views
            .iter()
            .enumerate()
            .filter(|(_, view)| !view.strip)
            .map(|(ix, view)| (ix, view.name.clone()))
            .collect();
        (hidden, this.deck.end.is_some(), absent)
    };

    let add = add_view_item(
        weak.clone(),
        state.clone(),
        workspace.clone(),
        host,
        None,
        window,
        cx,
    );
    let heading = weak.clone();
    let divider = weak.clone();
    let mut menu = menu
        .label(rox_i18n::t!("navigation-title"))
        .item(add)
        .item(
            PopupMenuItem::new(rox_i18n::t!("navigation-add-heading"))
                .icon(Icon::default().path(icons::A_LARGE_SMALL))
                .on_click(move |_, _, cx| {
                    if let Some(this) = heading.upgrade() {
                        let label = rox_i18n::t!("navigation-heading").to_string();
                        this.update(cx, |this, cx| {
                            this.edit(cx, |config| config.strip.push(StripEntry::heading(label)))
                        });
                    }
                }),
        )
        .item(
            PopupMenuItem::new(rox_i18n::t!("navigation-add-divider"))
                .icon(Icon::default().path(icons::MINUS))
                .on_click(move |_, _, cx| {
                    if let Some(this) = divider.upgrade() {
                        this.update(cx, |this, cx| {
                            this.edit(cx, |config| {
                                config.strip.push(StripEntry::Divider { divider: true })
                            })
                        });
                    }
                }),
        );

    let commanding = weak.clone();
    let commands = PopupMenu::build(window, cx, move |mut menu, window, cx| {
        for group in crate::keymap::Group::ALL.iter().copied() {
            let adding = commanding.clone();
            let list = PopupMenu::build(window, cx, move |mut menu, _, _| {
                let offered = crate::keymap::bindable().filter(|command| {
                    command.group == group && command.reach == crate::keymap::Reach::Global
                });
                for command in offered {
                    let adding = adding.clone();
                    let id = command.id;
                    menu = menu.item(
                        PopupMenuItem::new(crate::keymap::action_label(id)).on_click(
                            move |_, _, cx| {
                                if let Some(this) = adding.upgrade() {
                                    this.update(cx, |this, cx| {
                                        this.edit(cx, |config| {
                                            config.strip.push(StripEntry::command(id))
                                        })
                                    });
                                }
                            },
                        ),
                    );
                }
                menu
            });
            menu = menu.item(
                PopupMenuItem::submenu(SharedString::from(group.label()), list)
                    .icon(Icon::default().path(group.icon())),
            );
        }
        menu
    });
    menu = menu.item(
        PopupMenuItem::submenu(rox_i18n::t!("navigation-add-command"), commands)
            .icon(Icon::default().path(icons::SQUARE_TERMINAL)),
    );

    for block in absent {
        let (label, icon) = match block {
            Block::Pins => (rox_i18n::t!("navigation-add-pins"), icons::PIN),
            Block::Playlists => (rox_i18n::t!("navigation-add-playlists"), icons::LIST_MUSIC),
        };
        let adding = weak.clone();
        menu = menu.item(
            PopupMenuItem::new(label)
                .icon(Icon::default().path(icon))
                .on_click(move |_, _, cx| {
                    if let Some(this) = adding.upgrade() {
                        this.update(cx, |this, cx| {
                            this.edit(cx, |config| config.strip.push(StripEntry::block(block)))
                        });
                    }
                }),
        );
    }

    if !hidden.is_empty() {
        let shown = weak.clone();
        let list = PopupMenu::build(window, cx, move |mut menu, _, _| {
            for (ix, name) in hidden.iter().cloned() {
                let shown = shown.clone();
                menu = menu.item(PopupMenuItem::new(name).on_click(move |_, _, cx| {
                    if let Some(this) = shown.upgrade() {
                        this.update(cx, |this, cx| {
                            this.edit(cx, |config| config.set_on_strip(ix, true))
                        });
                    }
                }));
            }
            menu
        });
        menu = menu.item(
            PopupMenuItem::submenu(rox_i18n::t!("navigation-show-on-strip"), list)
                .icon(Icon::default().path(icons::EYE)),
        );
    }

    if has_end {
        return menu;
    }
    let picked = weak.clone();
    let picker = PopupMenu::build(window, cx, move |menu, window, cx| {
        let picked = picked.clone();
        composite::pick_items(
            menu,
            state.clone(),
            workspace.clone(),
            host,
            window,
            cx,
            move |panel, _, cx| {
                if let Some(this) = picked.upgrade() {
                    this.update(cx, |this, cx| this.set_end(Some(panel), cx));
                }
            },
        )
    });
    menu.item(
        PopupMenuItem::submenu(rox_i18n::t!("navigation-add-end-slot"), picker)
            .icon(Icon::default().path(icons::PLUS)),
    )
}

impl PanelSettings for NavigationPanel {
    fn composite(&self) -> bool {
        true
    }

    fn state(&self) -> AppState {
        self.state.clone()
    }

    fn chrome(&self) -> &PanelChrome {
        &self.deck.config.chrome
    }

    fn chrome_mut(&mut self) -> &mut PanelChrome {
        &mut self.deck.config.chrome
    }

    fn set_custom_title(&mut self, title: Option<String>, cx: &mut Context<Self>) {
        self.deck.config.chrome.title = title;
        panel::refresh_tab_panel(&self.tab_panel, cx);
        cx.notify();
    }

    fn behavior_section(
        &mut self,
        q: &Query,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Vec<Section> {
        let config = self.deck.config.clone();
        let rail = config.edge.rail();
        let strip = Section::bare(q, |rows| {
            rows.keyed(
                "navigation-edge",
                &[
                    "strip", "edge", "side", "rail", "tabs", "top", "bottom", "left", "right",
                ],
                choices_shared(
                    &[
                        (rox_i18n::t!("side-left"), NavEdge::Left),
                        (rox_i18n::t!("side-right"), NavEdge::Right),
                        (rox_i18n::t!("drawer-edge-top"), NavEdge::Top),
                        (rox_i18n::t!("drawer-edge-bottom"), NavEdge::Bottom),
                        (rox_i18n::t!("navigation-edge-none"), NavEdge::None),
                    ],
                    config.edge,
                    |this: &mut Self, edge, cx| this.edit(cx, |config| config.edge = edge),
                    cx,
                ),
            )
            .when(rail, |rows| {
                rows.keyed(
                    "navigation-rail-width",
                    &["rail", "width", "size"],
                    settings_ui::scalar(
                        &self.rail_scrub,
                        &self.value_edit,
                        config.rail_width.clamp(RAIL_MIN, RAIL_MAX),
                        settings_ui::span(RAIL_MIN, RAIL_MAX, " px").hard(),
                        |this: &mut Self, width, cx| {
                            this.edit(cx, |config| config.rail_width = width.round())
                        },
                        cx,
                    ),
                )
                .keyed(
                    "navigation-folded",
                    &["fold", "icons", "collapse"],
                    panel::toggle(
                        config.folded,
                        |this: &mut Self, on, cx| this.edit(cx, |config| config.folded = on),
                        cx,
                    ),
                )
                .keyed(
                    "navigation-fold-below",
                    &["fold", "auto", "narrow", "width"],
                    settings_ui::scalar(
                        &self.fold_scrub,
                        &self.value_edit,
                        config.fold_below.clamp(0., 2000.),
                        settings_ui::span(0., 2000., " px").hard(),
                        |this: &mut Self, width, cx| {
                            this.edit(cx, |config| config.fold_below = width.round())
                        },
                        cx,
                    ),
                )
                .keyed(
                    "navigation-fold-button",
                    &["fold", "button", "header"],
                    panel::toggle(
                        config.header.contains(&HeaderButton::Fold),
                        |this: &mut Self, on, cx| {
                            this.edit(cx, |config| {
                                config.header.retain(|button| *button != HeaderButton::Fold);
                                if on {
                                    config.header.push(HeaderButton::Fold);
                                }
                            })
                        },
                        cx,
                    ),
                )
                .keyed(
                    "navigation-counts",
                    &["count", "number", "total"],
                    panel::toggle(
                        config.counts,
                        |this: &mut Self, on, cx| this.edit(cx, |config| config.counts = on),
                        cx,
                    ),
                )
            })
            .when(config.edge != NavEdge::None, |rows| {
                rows.keyed(
                    "navigation-step-buttons",
                    &["back", "forward", "history", "button", "header"],
                    panel::toggle(
                        config.header.contains(&HeaderButton::Back)
                            || config.header.contains(&HeaderButton::Forward),
                        |this: &mut Self, on, cx| {
                            this.edit(cx, |config| {
                                config.header.retain(|button| *button == HeaderButton::Fold);
                                if on {
                                    config
                                        .header
                                        .splice(0..0, [HeaderButton::Back, HeaderButton::Forward]);
                                }
                            })
                        },
                        cx,
                    ),
                )
            })
            .keyed(
                "navigation-case",
                &["case", "upper", "capital", "letters"],
                choices_shared(
                    &[
                        (
                            rox_i18n::t!("navigation-case-as-written"),
                            LetterCase::AsWritten,
                        ),
                        (rox_i18n::t!("navigation-case-upper"), LetterCase::Upper),
                    ],
                    config.case,
                    |this: &mut Self, case, cx| this.edit(cx, |config| config.case = case),
                    cx,
                ),
            )
            .keyed(
                "navigation-active-mark",
                &["active", "mark", "pill", "bar", "bold", "highlight"],
                choices_shared(
                    &[
                        (rox_i18n::t!("navigation-mark-pill"), ActiveMark::Pill),
                        (rox_i18n::t!("navigation-mark-bar"), ActiveMark::Bar),
                        (rox_i18n::t!("navigation-mark-text"), ActiveMark::Text),
                    ],
                    config.active_mark,
                    |this: &mut Self, mark, cx| this.edit(cx, |config| config.active_mark = mark),
                    cx,
                ),
            )
            .when(config.end_slot, |rows| {
                rows.keyed(
                    "navigation-end-size",
                    &["end", "slot", "size", "search"],
                    settings_ui::scalar(
                        &self.end_scrub,
                        &self.value_edit,
                        config.end_size.clamp(0., 800.),
                        settings_ui::span(0., 800., " px").hard(),
                        |this: &mut Self, size, cx| {
                            this.edit(cx, |config| config.end_size = size.round())
                        },
                        cx,
                    ),
                )
            })
        });
        vec![strip, self.views_section(q, window, cx)]
    }
}

impl composite::Slots for NavigationPanel {
    fn remove_child(
        &mut self,
        old: EntityId,
        cx: &mut Context<Self>,
    ) -> Option<(usize, Arc<dyn PanelView>)> {
        let taken = self.deck.take(old)?;
        self.children_changed(cx);
        Some(taken)
    }

    fn refill_child(
        &mut self,
        ix: usize,
        panel: Arc<dyn PanelView>,
        cx: &mut Context<Self>,
    ) -> bool {
        let refilled = self.deck.refill(ix, panel, cx);
        if refilled {
            self.children_changed(cx);
        }
        refilled
    }
}

impl composite::Hosting for NavigationPanel {
    fn workspace(&self) -> WeakEntity<Workspace> {
        self.workspace.clone()
    }

    fn replace_child(
        &mut self,
        old: EntityId,
        new: Arc<dyn PanelView>,
        cx: &mut Context<Self>,
    ) -> bool {
        if !self.deck.replace(old, new) {
            return false;
        }
        self.children_changed(cx);
        true
    }
}

impl EventEmitter<PanelEvent> for NavigationPanel {}

impl EventEmitter<NavigationEvent> for NavigationPanel {}

impl Focusable for NavigationPanel {
    fn focus_handle(&self, _cx: &App) -> FocusHandle {
        self.focus.clone()
    }
}

impl Panel for NavigationPanel {
    fn panel_name(&self) -> &'static str {
        "navigation"
    }

    fn open_settings(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let slots = self.children();
        composite::open_slot_settings(&slots, window, cx);
    }

    fn title(&mut self, _window: &mut Window, _cx: &mut Context<Self>) -> impl IntoElement {
        panel::title_text(
            self.deck.config.chrome.title.as_deref(),
            rox_i18n::t!("navigation-title"),
        )
    }

    fn title_suffix(
        &mut self,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Option<impl IntoElement> {
        self.deck.active()?.clone().title_suffix(window, cx)
    }

    fn tab_name(&self, _cx: &App) -> Option<SharedString> {
        self.deck
            .config
            .chrome
            .title
            .clone()
            .map(SharedString::from)
    }

    fn locked(&self, _cx: &App) -> bool {
        self.deck.config.chrome.locked
    }

    fn max_size(&self, cx: &App) -> gpui::Size<Pixels> {
        panel::chrome_max_size(&self.deck.config.chrome, self.min_size(cx))
    }

    fn inner_padding(&self, _cx: &App) -> bool {
        false
    }

    fn set_active(&mut self, active: bool, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(child) = self.deck.active() {
            child.set_active(active, window, cx);
        }
        if let Some(end) = &self.deck.end {
            end.set_active(active, window, cx);
        }
    }

    /// The folded rail, or the tab row, beside the active view's own minimum.
    fn min_size(&self, cx: &App) -> gpui::Size<Pixels> {
        let floor = rox_dock::resizable::PANEL_MIN_SIZE;
        let view = self
            .deck
            .active()
            .map(|child| child.min_size(cx))
            .unwrap_or(gpui::size(floor, floor));
        let size = match self.deck.config.edge {
            NavEdge::Left | NavEdge::Right => {
                gpui::size(FOLDED_W + view.width, view.height.max(floor))
            }
            NavEdge::Top | NavEdge::Bottom => {
                gpui::size(view.width.max(floor), TAB_H + view.height)
            }
            NavEdge::None => gpui::size(view.width.max(floor), view.height.max(floor)),
        };
        panel::chrome_min_size(&self.deck.config.chrome, size)
    }

    fn dump(&self, cx: &App) -> PanelState {
        let mut state = PanelState::new(self);
        state.info = rox_dock::PanelInfo::panel(
            serde_json::to_value(self.deck.config.clone()).unwrap_or(serde_json::Value::Null),
        );
        state.children = self.deck.dump_children(cx);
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
        for child in self.deck.children() {
            child.on_removed(window, cx);
        }
    }

    fn dropdown_menu(
        &mut self,
        menu: PopupMenu,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> PopupMenu {
        let names = self.view_names();
        let entity = cx.entity();
        let list = PopupMenu::build(window, cx, move |mut menu, _, _| {
            for (ix, name) in names.iter().cloned().enumerate() {
                menu = menu.item(panel::check_row(
                    SharedString::from(name.clone()),
                    None,
                    move |this: &NavigationPanel| this.deck.config.active == ix,
                    {
                        let name = name.clone();
                        move |this: &mut Self, cx| {
                            this.request_view(&name, cx);
                        }
                    },
                    &entity,
                ));
            }
            menu
        });
        let mut menu = menu.item(
            PopupMenuItem::submenu(rox_i18n::t!("navigation-show-view"), list)
                .icon(Icon::default().path(icons::PANEL_LEFT)),
        );
        if self.deck.config.edge.rail() {
            menu = menu.item(panel::check_row(
                rox_i18n::t!("navigation-fold"),
                Some(icons::PANEL_LEFT),
                |this: &Self| this.deck.config.folded,
                |this, cx| this.toggle_fold(cx),
                &cx.entity(),
            ));
        }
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

impl Render for NavigationPanel {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        composite::introduce_slots(
            self.deck.children(),
            &self.tab_panel,
            &mut self.introduced,
            window,
            cx,
        );
        composite::lead_strip(self.deck.active(), cx);

        let chrome = self.deck.config.chrome.clone();
        panel::themed(&chrome, || self.body(window, cx))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use gpui::{TestAppContext, VisualTestContext};
    use rox_dock::{PanelInfo, PanelRegistry, register_panel};
    use serde_json::{Value, json};

    #[test]
    fn a_unit_counts_while_the_query_leaves_one_of_its_tracks() {
        use rox_library::order::Index;
        use rox_library::projection::Projection;
        use rox_library::rusqlite::Connection;
        use rox_library::{TrackRow, store};

        let track = |path: &str, artist: &str, album: &str| TrackRow {
            path: format!("/m/{path}.mp3"),
            title: path.into(),
            artist: artist.into(),
            album_artist: artist.into(),
            album: album.into(),
            ..Default::default()
        };
        let rows = [
            track("one", "Ana", "First"),
            track("two", "Ana", "First"),
            track("three", "Ana", "Second"),
            track("four", "Ben", "Third"),
        ];
        let mut conn = Connection::open_in_memory().unwrap();
        store::init_schema(&conn).unwrap();
        store::insert_batch(&mut conn, &rows).unwrap();
        let p = Projection::load_serial(&conn, true).unwrap();
        let index = Index::new(Arc::new(p.sort_canonical()));
        let left = |cut, query: &str| {
            let hits = rox_panels::hits(&p, query, &Default::default());
            units_left(index.units(&p, cut), hits.as_deref())
        };

        assert_eq!((left(Cut::Album, ""), left(Cut::Artist, "")), (3, 2));
        assert_eq!((left(Cut::Album, "ana"), left(Cut::Artist, "ana")), (2, 1));
        assert_eq!((left(Cut::Album, "two"), left(Cut::Artist, "two")), (1, 1));
        assert_eq!(
            (left(Cut::Album, "nope"), left(Cut::Artist, "nope")),
            (0, 0)
        );
    }

    /// A leaf that remembers a number and how often it was shown and hidden.
    struct Leaf {
        name: &'static str,
        info: PanelInfo,
        kept: u32,
        shown: u32,
        hidden: u32,
        focus: FocusHandle,
    }

    impl EventEmitter<PanelEvent> for Leaf {}

    impl Focusable for Leaf {
        fn focus_handle(&self, _cx: &App) -> FocusHandle {
            self.focus.clone()
        }
    }

    impl Panel for Leaf {
        fn panel_name(&self) -> &'static str {
            self.name
        }

        fn set_active(&mut self, active: bool, _window: &mut Window, _cx: &mut Context<Self>) {
            if active {
                self.shown += 1;
            } else {
                self.hidden += 1;
            }
        }

        fn dump(&self, _cx: &App) -> PanelState {
            PanelState {
                panel_name: self.name.to_string(),
                children: Vec::new(),
                info: self.info.clone(),
            }
        }
    }

    impl Render for Leaf {
        fn render(&mut self, _window: &mut Window, _cx: &mut Context<Self>) -> impl IntoElement {
            div()
        }
    }

    fn of(panel: &Arc<dyn PanelView>) -> Entity<Leaf> {
        panel.view().downcast::<Leaf>().expect("a leaf")
    }

    fn window(cx: &mut TestAppContext) -> &mut VisualTestContext {
        let cx = cx.add_empty_window();
        cx.update(|_, cx| {
            for name in [
                "library",
                "album grid",
                "artist grid",
                "playlists",
                "search",
                "queue",
            ] {
                register_panel(cx, name, move |_, _, info, _, cx| {
                    Box::new(cx.new(|cx| Leaf {
                        name,
                        info: info.clone(),
                        kept: 0,
                        shown: 0,
                        hidden: 0,
                        focus: cx.focus_handle(),
                    }))
                });
            }
        });
        cx
    }

    fn leaf_dump(name: &str) -> Value {
        json!({ "panel_name": name, "children": [], "info": { "panel": { "title": name } } })
    }

    /// Three views on a left rail under a heading, and a search in the end slot.
    fn saved() -> Value {
        json!({
            "panel_name": "navigation",
            "children": [leaf_dump("library"), leaf_dump("album grid"), leaf_dump("queue"), leaf_dump("search")],
            "info": { "panel": {
                "title": "Main",
                "edge": "left",
                "rail_width": 232.0,
                "folded": false,
                "fold_below": 760.0,
                "case": "as_written",
                "active_mark": "bar",
                "counts": true,
                "header": ["fold"],
                "end_slot": true,
                "end_size": 0.0,
                "active": 1,
                "views": [
                    { "name": "Songs", "icon": "icons/music.svg", "count": "tracks" },
                    { "name": "Albums", "count": "albums" },
                    { "name": "Queue", "strip": false }
                ],
                "strip": [
                    { "heading": "Library" },
                    { "view": "Songs" },
                    { "view": "Albums" },
                    { "divider": true }
                ]
            } }
        })
    }

    fn deck_from(dump: &Value, window: &mut Window, cx: &mut App) -> Deck {
        let state: PanelState = serde_json::from_value(dump.clone()).expect("a panel dump");
        let slots = state
            .children
            .iter()
            .map(|child| {
                Some(Arc::from(PanelRegistry::build_panel(
                    &child.panel_name,
                    gpui::WeakEntity::new_invalid(),
                    child,
                    &child.info,
                    window,
                    cx,
                )))
            })
            .collect();
        let config: NavigationConfig = panel::config_from_info(&state.info);
        Deck::restore(config, slots, cx)
    }

    fn dumped(deck: &Deck, cx: &App) -> Value {
        let state = PanelState {
            panel_name: "navigation".into(),
            children: deck.dump_children(cx),
            info: rox_dock::PanelInfo::panel(serde_json::to_value(deck.config.clone()).unwrap()),
        };
        serde_json::to_value(state).unwrap()
    }

    #[gpui::test]
    fn a_saved_navigation_restores_and_saves_back_unchanged(cx: &mut TestAppContext) {
        let cx = window(cx);
        cx.update(|window, cx| {
            let deck = deck_from(&saved(), window, cx);
            assert_eq!(deck.views().len(), 3);
            assert!(deck.end().is_some(), "the last child fills the end slot");
            assert_eq!(deck.active_name(), Some("Albums"));
            assert_eq!(dumped(&deck, cx), saved());
        });
    }

    #[gpui::test]
    fn a_layout_with_no_entries_names_each_view_for_its_panel(cx: &mut TestAppContext) {
        let cx = window(cx);
        let dump = json!({
            "panel_name": "navigation",
            "children": [leaf_dump("library"), leaf_dump("library"), leaf_dump("queue")],
            "info": { "panel": { "active": 9 } }
        });
        cx.update(|window, cx| {
            let deck = deck_from(&dump, window, cx);
            let names: Vec<&str> = deck.config.views.iter().map(|v| v.name.as_str()).collect();
            assert_eq!(names, ["Library", "Library 2", "Queue"]);
            assert_eq!(
                deck.config.strip_order(),
                [0, 1, 2],
                "every view lands on the strip"
            );
            assert_eq!(
                deck.config.active, 2,
                "a stale active stays inside the views"
            );
            assert!(deck.end().is_none());
        });
    }

    #[gpui::test]
    fn a_view_switches_by_name_and_says_so(cx: &mut TestAppContext) {
        let cx = window(cx);
        cx.update(|window, cx| {
            let mut deck = deck_from(&saved(), window, cx);
            let songs = deck.views()[0].clone();
            let albums = deck.views()[1].clone();

            let event = deck.show_named("Songs", window, cx);
            assert_eq!(
                event,
                Some(NavigationEvent::ViewChanged {
                    from: Some("Albums".into()),
                    to: "Songs".into(),
                })
            );
            assert_eq!(deck.config.active, 0);
            assert_eq!(
                of(&albums).read(cx).hidden,
                1,
                "the old view was told it's hidden"
            );
            assert_eq!(of(&songs).read(cx).shown, 1, "the new one that it shows");

            assert_eq!(
                deck.show_named("Songs", window, cx),
                None,
                "already showing"
            );
            assert_eq!(deck.show_named("Nowhere", window, cx), None, "no such view");
            assert_eq!(
                deck.show_named("Queue", window, cx)
                    .map(|_| deck.config.active),
                Some(2),
                "a view off the strip still shows by name"
            );
        });
    }

    #[gpui::test]
    fn a_view_keeps_its_state_across_switches(cx: &mut TestAppContext) {
        let cx = window(cx);
        cx.update(|window, cx| {
            let mut deck = deck_from(&saved(), window, cx);
            let albums = deck.views()[1].clone();
            of(&albums).update(cx, |leaf, _| leaf.kept = 42);

            deck.show_named("Songs", window, cx);
            deck.show_named("Queue", window, cx);
            deck.show_named("Albums", window, cx);

            let back = deck.active().expect("a view shows").clone();
            assert_eq!(
                back.view().entity_id(),
                albums.view().entity_id(),
                "the same panel"
            );
            assert_eq!(of(&back).read(cx).kept, 42, "with what it held");
        });
    }

    #[gpui::test]
    fn a_switch_fades_and_a_reorder_drops_the_fade(cx: &mut TestAppContext) {
        let cx = window(cx);
        cx.update(|window, cx| {
            let mut deck = deck_from(&saved(), window, cx);
            assert_eq!(deck.fade(), None, "nothing fades at rest");

            deck.show_named("Songs", window, cx);
            if !settings::reduce_motion() {
                let (leaving, u) = deck.fade().expect("fading");
                assert_eq!(leaving, 1);
                assert!(u < 1.);
            }

            let queue = deck.views()[2].view().entity_id();
            deck.take(queue);
            assert_eq!(deck.fade(), None);
        });
    }

    #[gpui::test]
    fn a_closed_view_comes_back_with_its_entry(cx: &mut TestAppContext) {
        let cx = window(cx);
        cx.update(|window, cx| {
            let mut deck = deck_from(&saved(), window, cx);
            let songs = deck.views()[0].clone();
            let (ix, taken) = deck.take(songs.view().entity_id()).expect("held");
            assert_eq!(ix, 0);
            assert_eq!(deck.config.view_index("Songs"), None);
            assert!(!deck.config.strip.iter().any(|e| e.names("Songs")));
            assert_eq!(
                deck.active_name(),
                Some("Albums"),
                "the shown view stays shown"
            );

            assert!(deck.refill(ix, taken, cx));
            assert_eq!(deck.config.views[0].name, "Songs");
            assert_eq!(
                deck.config.views[0].icon.as_deref(),
                Some("icons/music.svg")
            );
            assert_eq!(
                deck.config.strip[1],
                StripEntry::View {
                    view: "Songs".into()
                },
                "back under its heading"
            );

            let end = deck.end().clone().expect("an end slot");
            let (ix, end) = deck.take(end.view().entity_id()).expect("held");
            assert_eq!(ix, END_IX);
            assert!(!deck.config.end_slot);
            assert!(deck.refill(ix, end, cx));
            assert!(deck.config.end_slot && deck.end().is_some());
        });
    }

    #[gpui::test]
    fn a_view_added_under_a_heading_joins_its_section(cx: &mut TestAppContext) {
        let cx = window(cx);
        cx.update(|window, cx| {
            let mut deck = deck_from(&saved(), window, cx);
            let dump: PanelState = serde_json::from_value(leaf_dump("playlists")).unwrap();
            let panel: Arc<dyn PanelView> = Arc::from(PanelRegistry::build_panel(
                "playlists",
                gpui::WeakEntity::new_invalid(),
                &dump,
                &dump.info,
                window,
                cx,
            ));

            let ix = deck.add(panel.clone(), Some(0), cx);
            let name = deck.config.views[ix].name.clone();
            assert_eq!(
                deck.views()[ix].view().entity_id(),
                panel.view().entity_id()
            );
            assert_eq!(
                deck.config.strip[3],
                StripEntry::View { view: name },
                "after Albums, ahead of the divider"
            );
            assert_eq!(deck.config.strip_order(), [0, 1, ix]);

            let other: Arc<dyn PanelView> = Arc::from(PanelRegistry::build_panel(
                "playlists",
                gpui::WeakEntity::new_invalid(),
                &dump,
                &dump.info,
                window,
                cx,
            ));
            let last = deck.add(other, None, cx);
            assert_eq!(
                deck.config.strip.last(),
                Some(&StripEntry::View {
                    view: deck.config.views[last].name.clone()
                }),
                "the corner + still adds at the end"
            );
        });
    }

    #[gpui::test]
    fn back_and_forward_retrace_the_switches_without_adding_any(cx: &mut TestAppContext) {
        let cx = window(cx);
        cx.update(|window, cx| {
            let mut deck = deck_from(&saved(), window, cx);
            deck.show_named("Songs", window, cx);
            deck.show_named("Queue", window, cx);
            assert_eq!(deck.history.views(), ["Albums", "Songs", "Queue"]);

            let event = deck.step(true, window, cx);
            assert_eq!(
                event,
                Some(NavigationEvent::ViewChanged {
                    from: Some("Queue".into()),
                    to: "Songs".into(),
                }),
                "a step says so like any switch"
            );
            assert_eq!(
                deck.step(true, window, cx).map(|_| deck.config.active),
                Some(1)
            );
            assert_eq!(deck.step(true, window, cx), None, "nothing further back");
            assert_eq!(
                deck.history.views(),
                ["Albums", "Songs", "Queue"],
                "stepping adds nothing"
            );

            assert!(deck.step(false, window, cx).is_some());
            assert_eq!(deck.active_name(), Some("Songs"));

            deck.show_named("Albums", window, cx);
            assert_eq!(
                deck.history.views(),
                ["Albums", "Songs", "Albums"],
                "a switch after a step back drops what was ahead"
            );
            assert_eq!(deck.step(false, window, cx), None);
        });
    }

    #[gpui::test]
    fn a_step_passes_over_a_view_closed_since(cx: &mut TestAppContext) {
        let cx = window(cx);
        cx.update(|window, cx| {
            let mut deck = deck_from(&saved(), window, cx);
            deck.show_named("Songs", window, cx);
            deck.show_named("Queue", window, cx);

            let songs = deck.views()[0].view().entity_id();
            deck.take(songs);
            assert!(deck.step(true, window, cx).is_some());
            assert_eq!(deck.active_name(), Some("Albums"));
        });
    }

    #[gpui::test]
    fn a_search_finds_which_view_holds_a_panel(cx: &mut TestAppContext) {
        let cx = window(cx);
        cx.update(|window, cx| {
            let deck = deck_from(&saved(), window, cx);
            let queue = deck.views()[2].view().entity_id();
            let end = deck.end().clone().expect("an end slot").view().entity_id();

            assert_eq!(deck.view_of(queue), Some(2));
            assert_eq!(deck.view_of(end), None, "the end slot shows already");
        });
    }

    /// `saved` with a Pinned block and a Playlists block, and three pins.
    fn with_pins() -> Value {
        let mut dump = saved();
        let panel = &mut dump["info"]["panel"];
        panel["strip"].as_array_mut().unwrap().extend([
            json!({ "heading": "Pinned", "add": "playlist", "block": "pins" }),
            json!({ "heading": "Playlists", "block": "playlists" }),
        ]);
        panel["pins"] = json!([
            { "playlist": 12 },
            { "album": { "artist": "Claude Debussy", "title": "Suite bergamasque" } },
            { "artist": "Erik Satie" }
        ]);
        dump
    }

    #[gpui::test]
    fn pins_and_blocks_round_trip_in_the_config(cx: &mut TestAppContext) {
        let cx = window(cx);
        cx.update(|window, cx| {
            let deck = deck_from(&with_pins(), window, cx);
            assert_eq!(
                deck.config.pins,
                [
                    Pin::Playlist(12),
                    Pin::Album {
                        artist: "Claude Debussy".into(),
                        title: "Suite bergamasque".into(),
                    },
                    Pin::Artist("Erik Satie".into()),
                ]
            );
            assert!(deck.config.has_block(Block::Pins));
            assert!(deck.config.has_block(Block::Playlists));
            assert_eq!(dumped(&deck, cx), with_pins());
        });
    }

    #[gpui::test]
    fn a_config_without_pins_saves_byte_identical(cx: &mut TestAppContext) {
        let cx = window(cx);
        cx.update(|window, cx| {
            let deck = deck_from(&saved(), window, cx);
            assert_eq!(
                serde_json::to_string(&dumped(&deck, cx)).unwrap(),
                serde_json::to_string(&saved()).unwrap(),
                "no pins key, and headings without blocks write no block keys"
            );
        });
    }

    #[test]
    fn a_pin_goes_on_once_and_comes_off() {
        let mut config = NavigationConfig::default();
        let album = Pin::Album {
            artist: String::new(),
            title: "Untitled".into(),
        };
        assert!(config.pin(Pin::Playlist(3)));
        assert!(config.pin(album.clone()));
        assert!(!config.pin(Pin::Playlist(3)), "pinned already");
        assert_eq!(config.pins, [Pin::Playlist(3), album.clone()]);

        config.move_pin(1, true);
        assert_eq!(config.pins, [album.clone(), Pin::Playlist(3)]);
        config.move_pin(0, true);
        assert_eq!(config.pins[0], album, "the first can't go higher");

        assert!(config.unpin(&album));
        assert!(!config.unpin(&album), "gone already");
        assert_eq!(config.pins, [Pin::Playlist(3)]);
    }

    #[test]
    fn a_dropped_section_takes_its_heading_and_block_and_nothing_else() {
        let rows = vec![
            Row::View(0),
            Row::Heading(1, "Pinned".into(), None),
            Row::Block(1, Block::Pins),
            Row::Divider(2),
            Row::Heading(3, "Playlists".into(), None),
            Row::Block(3, Block::Playlists),
        ];

        let kept = without_sections(rows, &[1]);

        assert!(matches!(
            kept[..],
            [
                Row::View(0),
                Row::Divider(2),
                Row::Heading(3, ..),
                Row::Block(3, Block::Playlists)
            ]
        ));
    }

    #[test]
    fn unknown_blocks_and_pins_drop_alone() {
        let config: NavigationConfig = serde_json::from_value(json!({
            "strip": [
                { "heading": "Later", "block": "stations", "add": "folder" },
                { "heading": "Pinned", "block": "pins" }
            ],
            "pins": [{ "playlist": 1 }, { "station": 3 }, { "artist": "Erik Satie" }],
        }))
        .unwrap();

        assert_eq!(
            config.strip,
            [
                StripEntry::heading("Later"),
                StripEntry::Heading {
                    heading: "Pinned".into(),
                    add: None,
                    block: Some(Block::Pins),
                },
            ],
            "the heading stays without what it couldn't read"
        );
        assert_eq!(
            config.pins,
            [Pin::Playlist(1), Pin::Artist("Erik Satie".into())]
        );
    }

    #[gpui::test]
    fn a_pin_click_finds_the_view_for_its_kind(cx: &mut TestAppContext) {
        let cx = window(cx);
        let dump = json!({
            "panel_name": "navigation",
            "children": [
                leaf_dump("library"),
                leaf_dump("playlists"),
                leaf_dump("artist grid"),
                leaf_dump("album grid"),
                leaf_dump("queue"),
            ],
            "info": { "panel": { "active": 0 } }
        });
        cx.update(|window, cx| {
            let deck = deck_from(&dump, window, cx);
            let find = |pin: &Pin, active: usize| {
                pins::holder(deck.views(), &[active], pins::kinds(pin), cx).map(|(ix, path)| {
                    assert_eq!(path.len(), 1, "a view that is the panel is the whole way");
                    ix
                })
            };
            let album = Pin::Album {
                artist: "Claude Debussy".into(),
                title: "Suite bergamasque".into(),
            };

            assert_eq!(find(&Pin::Playlist(1), 0), Some(1));
            assert_eq!(find(&Pin::Artist("Erik Satie".into()), 0), Some(2));
            assert_eq!(
                find(&album, 0),
                Some(3),
                "an album grid over the library, though the library shows"
            );
            assert_eq!(find(&album, 4), Some(3));

            let views = &deck.views()[..3];
            assert_eq!(
                pins::holder(views, &[0], pins::kinds(&album), cx).map(|(ix, _)| ix),
                Some(0),
                "the library when no view holds an album grid"
            );
            let views = &deck.views()[4..];
            assert!(
                pins::holder(views, &[0], pins::kinds(&Pin::Playlist(1)), cx).is_none(),
                "no view fits"
            );
        });
    }

    #[gpui::test]
    fn a_pin_tries_the_views_named_first(cx: &mut TestAppContext) {
        let cx = window(cx);
        let dump = json!({
            "panel_name": "navigation",
            "children": [leaf_dump("album grid"), leaf_dump("queue"), leaf_dump("album grid")],
            "info": { "panel": { "active": 0 } }
        });
        cx.update(|window, cx| {
            let deck = deck_from(&dump, window, cx);
            let album = Pin::Album {
                artist: "Claude Debussy".into(),
                title: "Suite bergamasque".into(),
            };
            let find = |first: &[usize]| {
                pins::holder(deck.views(), first, pins::kinds(&album), cx).map(|(ix, _)| ix)
            };

            assert_eq!(find(&[0]), Some(0));
            assert_eq!(
                find(&[2, 0]),
                Some(2),
                "the counted view before the showing one"
            );
            assert_eq!(
                find(&[1, 2]),
                Some(2),
                "a named view that can't hold it is passed"
            );
            assert_eq!(find(&[9]), Some(0), "a name past the views is ignored");
        });
    }

    #[test]
    fn next_and_previous_go_round_the_strip() {
        let order = [0, 1, 3];
        assert_eq!(cycle(&order, Some(1), 1), Some(3));
        assert_eq!(
            cycle(&order, Some(3), 1),
            Some(0),
            "the end wraps to the start"
        );
        assert_eq!(cycle(&order, Some(0), -1), Some(3));
        assert_eq!(
            cycle(&order, Some(2), 1),
            Some(0),
            "a view off the strip starts from the top"
        );
        assert_eq!(cycle(&[], Some(0), 1), None);
        assert_eq!(cycle(&[4], Some(4), 1), Some(4));
    }

    #[test]
    fn a_folded_rail_shows_its_end_slot_as_an_icon() {
        let mut config = NavigationConfig {
            end_slot: true,
            fold_below: 760.,
            ..NavigationConfig::default()
        };
        assert!(!config.end_as_icon(900.), "an open rail draws the panel");
        assert!(config.end_as_icon(700.));
        assert_eq!(
            config.end_click(700.),
            EndClick::Float,
            "the width would fold it again"
        );

        config.folded = true;
        assert!(config.end_as_icon(900.));
        assert_eq!(config.end_click(900.), EndClick::Unfold);
        assert_eq!(
            config.end_click(700.),
            EndClick::Float,
            "unfolding the saved fold leaves the width fold"
        );

        config.end_slot = false;
        assert!(!config.end_as_icon(900.), "no end slot, no icon");

        config.end_slot = true;
        config.edge = NavEdge::Top;
        assert!(!config.end_as_icon(10.), "tabs never fold");
    }

    #[test]
    fn the_rail_folds_below_its_width_and_tabs_never_do() {
        let mut config = NavigationConfig {
            fold_below: 760.,
            ..NavigationConfig::default()
        };
        assert!(!config.folded_at(900.));
        assert!(config.folded_at(700.));
        assert!(
            !config.folded,
            "the width folds the draw, not the saved state"
        );

        config.fold_below = 0.;
        assert!(!config.folded_at(10.), "zero never folds");
        config.folded = true;
        assert!(config.folded_at(2000.));

        config.edge = NavEdge::Top;
        assert!(!config.folded_at(10.));
        config.edge = NavEdge::None;
        assert!(!config.folded_at(10.));
    }

    #[test]
    fn the_strip_sits_on_each_edge() {
        let at = |edge| placement(edge).map(|p| (p.row, p.strip_first));
        assert_eq!(at(NavEdge::Left), Some((true, true)));
        assert_eq!(at(NavEdge::Right), Some((true, false)));
        assert_eq!(at(NavEdge::Top), Some((false, true)));
        assert_eq!(at(NavEdge::Bottom), Some((false, false)));
        assert_eq!(at(NavEdge::None), None);

        assert!(NavEdge::Left.rail() && NavEdge::Right.rail());
        assert!(NavEdge::Top.tabs() && NavEdge::Bottom.tabs());
        assert!(!NavEdge::None.rail() && !NavEdge::None.tabs());

        for (edge, written) in [
            (NavEdge::Left, "left"),
            (NavEdge::Right, "right"),
            (NavEdge::Top, "top"),
            (NavEdge::Bottom, "bottom"),
            (NavEdge::None, "none"),
        ] {
            assert_eq!(serde_json::to_value(edge).unwrap(), written);
        }
    }

    #[test]
    fn a_rename_follows_into_the_strip_and_refuses_a_taken_name() {
        let mut config = NavigationConfig::default();
        config.insert_view(0, NavView::named("Home"), None);
        config.insert_view(1, NavView::named("Search"), None);
        config.strip.insert(0, StripEntry::heading("Go"));

        assert!(config.rename_view(0, "Start"));
        assert_eq!(
            config.strip[1],
            StripEntry::View {
                view: "Start".into()
            }
        );
        assert!(!config.rename_view(1, "Start"), "taken");
        assert!(!config.rename_view(1, "  "), "empty");
        assert!(config.rename_view(1, "Search"), "its own name is fine");
    }

    #[test]
    fn hiding_a_view_takes_it_off_the_strip_and_back_to_the_end() {
        let mut config = NavigationConfig::default();
        for name in ["A", "B", "C"] {
            let ix = config.views.len();
            config.insert_view(ix, NavView::named(name), None);
        }
        config.set_on_strip(0, false);
        assert_eq!(config.strip_order(), [1, 2]);
        config.set_on_strip(0, true);
        assert_eq!(config.strip_order(), [1, 2, 0]);
    }

    /// Home, Search, then a Library heading over Songs and Albums, a divider, Settings, and a
    /// Playlists block with a view under it.
    fn sectioned() -> NavigationConfig {
        let mut config: NavigationConfig = serde_json::from_value(json!({
            "views": [
                { "name": "Home" }, { "name": "Songs" }, { "name": "Albums" },
                { "name": "Settings" }, { "name": "Mixes" },
            ],
            "strip": [
                { "view": "Home" },
                { "command": "open_quick_play" },
                { "heading": "Library" },
                { "view": "Songs" },
                { "view": "Albums" },
                { "divider": true },
                { "view": "Settings" },
                { "heading": "Playlists", "add": "playlist", "block": "playlists" },
                { "view": "Mixes" },
            ],
        }))
        .unwrap();
        config.normalize();
        config
    }

    #[test]
    fn a_view_added_from_an_entry_lands_right_after_it() {
        let config = sectioned();
        assert_eq!(config.add_spot(0), 1, "after a view");
        assert_eq!(config.add_spot(1), 2, "after a command");
        assert_eq!(config.add_spot(5), 6, "after a divider");
        assert_eq!(config.add_spot(8), 9, "after the last entry");
        assert_eq!(
            config.add_spot(99),
            9,
            "an entry that's gone sends it to the end"
        );
    }

    #[test]
    fn a_view_added_from_a_heading_ends_its_section() {
        let mut config = sectioned();
        assert_eq!(
            config.add_spot(2),
            5,
            "before the divider that closes Library"
        );

        config.strip.truncate(5);
        assert_eq!(
            config.add_spot(2),
            5,
            "a heading with nothing after its section"
        );

        let mut config = sectioned();
        config.strip.insert(5, StripEntry::heading("More"));
        assert_eq!(config.add_spot(2), 5, "before the next heading");
        assert_eq!(config.add_spot(5), 6, "an empty heading takes it first");
    }

    #[test]
    fn a_view_added_from_a_block_lands_right_under_its_list() {
        let config = sectioned();
        assert_eq!(config.add_spot(7), 8, "ahead of the views under the block");
    }

    #[test]
    fn unreadable_entries_drop_alone() {
        let config: NavigationConfig = serde_json::from_value(json!({
            "views": [{ "name": "A" }, { "nope": 1 }],
            "strip": [{ "view": "A" }, { "pins": true }, { "divider": true }],
            "header": ["fold", "warp"],
        }))
        .unwrap();
        assert_eq!(config.views.len(), 1);
        assert_eq!(config.strip.len(), 2);
        assert_eq!(config.header, [HeaderButton::Fold]);
    }

    #[test]
    fn a_command_entry_round_trips_and_stays_through_a_settle() {
        let strip = json!([
            { "view": "A" },
            { "command": "open_quick_play", "name": "Search", "icon": "icons/search.svg" },
            { "command": "open_settings" },
            { "heading": "Library" },
            { "command": 3 },
        ]);
        let mut config: NavigationConfig = serde_json::from_value(json!({
            "views": [{ "name": "A" }],
            "strip": strip,
        }))
        .unwrap();
        config.normalize();

        assert_eq!(
            config.strip,
            [
                StripEntry::View { view: "A".into() },
                StripEntry::Command {
                    command: "open_quick_play".into(),
                    name: Some("Search".into()),
                    icon: Some("icons/search.svg".into()),
                },
                StripEntry::command("open_settings"),
                StripEntry::heading("Library"),
            ],
            "an entry that isn't one drops alone"
        );
        assert_eq!(
            config.strip_order(),
            [0],
            "a command isn't a view to step to"
        );
        assert_eq!(
            serde_json::to_value(&config.strip).unwrap(),
            json!([
                { "view": "A" },
                { "command": "open_quick_play", "name": "Search", "icon": "icons/search.svg" },
                { "command": "open_settings" },
                { "heading": "Library" },
            ])
        );
    }

    #[test]
    fn tabs_that_dont_fit_leave_room_for_the_chevron() {
        let widths = [80., 80., 80.];
        assert_eq!(tabs_that_fit(&widths, 10., 260.), 3);
        assert_eq!(tabs_that_fit(&widths, 10., 259.), 2);
        assert_eq!(tabs_that_fit(&widths, 10., 150.), 1);
        assert_eq!(tabs_that_fit(&widths, 10., 40.), 0);
    }

    #[test]
    fn the_cursor_steps_along_the_strip_and_stops_at_its_ends() {
        let order = [2, 0, 1];
        assert_eq!(step(&order, None, 1), Some(2));
        assert_eq!(step(&order, Some(2), 1), Some(0));
        assert_eq!(step(&order, Some(1), 1), Some(1));
        assert_eq!(step(&order, Some(2), -1), Some(2));
        assert_eq!(step(&[], Some(0), 1), None);
    }
}
