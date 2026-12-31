use std::collections::{BTreeMap, HashSet};
use std::path::PathBuf;
use std::rc::Rc;
use std::sync::{Arc, RwLock};

use gpui::{
    AbsoluteLength, Along as _, AnyElement, AnyWindowHandle, App, Axis, Bounds, ClipboardItem,
    Context, DismissEvent, Div, Element, Entity, EntityId, EventEmitter, FocusHandle,
    Focusable as _, GlobalElementId, HighlightStyle, InspectorElementId, LayoutId, MouseButton,
    MouseDownEvent, MouseMoveEvent, Pixels, Point, Rgba, ScrollHandle, SharedString, Size,
    Stateful, StyledText, Subscription, TitlebarOptions, UniformListScrollHandle, WeakEntity,
    Window, WindowBounds, WindowHandle, WindowOptions, anchored, canvas, div, fill,
    linear_color_stop, linear_gradient, point, prelude::*, px, relative, size,
};
use gpui_component::button::Button;
use gpui_component::menu::{PopupMenu, PopupMenuItem};
use gpui_component::{Icon, Root};
use rox_design::palette::deferred;
use rox_dock::{OpenPanelSettings, Panel, PanelInfo, PanelState, PanelView, TabPanel};
use serde::{Deserialize, Serialize};

use crate::actions::{FocusSearch, SeekBackward, SeekForward, TogglePlayback};
use crate::grouping_adds;
use crate::pin::Pin;
use crate::query::shared_query::SharedQuery;
use crate::toast::{self, Toast};
use rox_core::{QUEUE_CAP, settings};
use rox_design::assets::icons;
use rox_design::palette::{EdgeFadeStyle, PanelTheme};
use rox_design::{palette, tokens};
use rox_playback::engine::shuffle_slice;
use rox_services::backdrop::{NowPlayingArt, WindowBackdrop};
use rox_services::catalog::Library;
use rox_services::cues::Cues;
use rox_services::discord_presence::DiscordPresence;
use rox_services::history::History;
use rox_services::lastfm::Scrobbler;
use rox_services::librefm::LibreFm;
use rox_services::listenbrainz::ListenBrainz;
use rox_services::lyrics_lookup::LyricsLookup;
use rox_services::player::{AbState, FadeView, Player, fmt_time};
use rox_services::portraits::Portraits;
use rox_services::radio::Radio;
use rox_services::selection::Selection;
use rox_services::thumbs::Thumbs;
use rox_services::whole_pick;

pub mod arrange;
pub use arrange::*;

pub mod shader;
pub use shader::PanelShader;

pub use rox_panel_kit::ui::{PageBody, Query, Rows, Section};
pub use rox_panel_kit::{
    Align, FlickState, ModeSpec, PANEL_NAV_CONTEXT, PatternNote, RailLabel, ResumeIdle,
    SLIDER_STEP, ScrubState, SliderWidth, TYPE_AHEAD_CYCLE_CONTEXT, Tip, Tone, TrackedImage,
    VAlign, ValueEdit, Valued, align_rows, banner, banner_flow, banner_with, check_row, choices,
    choices_gated, choices_icons, choices_shared, display_name, flick_on_paint_axis, follow_panel,
    font_picker, fraction_volume, glide_snap_axis, glide_step, glide_step_axis, glide_target,
    glide_target_at, glide_target_axis, icon_choices, icon_control, icon_control_sized,
    icon_toggles, item_in_view, items, justify, justify_v, language_picker, letter_rail, list_nav,
    locked_unless, mode_list, paint_slider, paint_volume_slider, paint_volume_slider_vertical,
    panel_nav_context, pattern_input, picker, scrub_on_paint, scrub_on_paint_vertical,
    setting_block, setting_block_noted, setting_row, setting_row_dyn, setting_row_noted,
    setting_row_wrap, title_text, toggle, toggle_face, toggle_locked, toggles_shared,
    tracking_rows, type_ahead_context, type_ahead_fade, type_ahead_grow, type_ahead_hit,
    type_ahead_live, type_ahead_overlay, type_ahead_scan, valign_rows, value_dial_edit,
    value_slider_edit, value_slider_edit_between, value_slider_edit_over, value_slider_edit_sized,
    valued, window_body, workspace_body,
};

#[derive(Clone)]
pub struct AppState {
    pub library: Entity<Library>,
    pub player: Entity<Player>,
    pub selection: Entity<Selection>,
    pub cues: Entity<Cues>,
    pub query: Entity<SharedQuery>,
    pub tab_hosts: Entity<TabHosts>,
    /// One per workspace, so a press reaches that window's panels and no other's.
    pub jumps: Entity<Jumps>,
    pub now_art: Entity<NowPlayingArt>,
    pub thumbs: Entity<Thumbs>,
    pub portraits: Entity<Portraits>,
    /// One per player: a second copy would fire the scrobble and the cover lookup twice per song.
    pub radio: Entity<Radio>,
    pub lyrics_lookup: Entity<LyricsLookup>,
    pub scrobbler: Entity<Scrobbler>,
    pub listenbrainz: Entity<ListenBrainz>,
    pub librefm: Entity<LibreFm>,
    pub history: Entity<History>,
    pub discord: Entity<DiscordPresence>,
    pub signals: Arc<rox_viz::signal::SignalHub>,
}

impl AppState {
    pub fn scrobble_marker(&self, cx: &gpui::App) -> Option<f32> {
        let scrobbler = self.scrobbler.read(cx);
        let armed = scrobbler.scrobbling()
            && (scrobbler.connected()
                || self.listenbrainz.read(cx).connected()
                || self.librefm.read(cx).connected());
        armed.then(|| scrobbler.marker()).flatten()
    }
}

/// The dock makes tab panels on its own when a tab is dragged into a split, and announces none.
#[derive(Default)]
pub struct TabHosts {
    hosts: Vec<WeakEntity<TabPanel>>,
}

impl TabHosts {
    pub fn report(&mut self, tabs: WeakEntity<TabPanel>) {
        if self.hosts.iter().any(|t| t.entity_id() == tabs.entity_id()) {
            return;
        }
        self.hosts.push(tabs);
    }

    pub fn groups(&self) -> Vec<Entity<TabPanel>> {
        self.hosts
            .iter()
            .filter_map(|tabs| tabs.upgrade())
            .collect()
    }

    pub fn last_live(&self, cx: &App) -> Option<Entity<TabPanel>> {
        self.hosts.iter().rev().find_map(|tabs| {
            let tabs = tabs.upgrade()?;
            tabs.read(cx).visible(cx).then_some(tabs)
        })
    }
}

#[derive(Default)]
pub struct Jumps;

/// One jump to the playing track, as the panels following it hear it.
pub struct Jump {
    /// The panels it moves. None moves every panel in the window.
    within: Option<Vec<EntityId>>,
    /// The view holding them comes on screen with this jump.
    opening: bool,
}

impl EventEmitter<Jump> for Jumps {}

impl Jumps {
    pub fn jump(&mut self, cx: &mut Context<Self>) {
        cx.emit(Jump {
            within: None,
            opening: false,
        });
    }

    /// Jumps in `panels` alone. A grid elsewhere would replace the shared selection with its
    /// own pick, or filter the library by it.
    pub fn jump_within(&mut self, panels: Vec<EntityId>, opening: bool, cx: &mut Context<Self>) {
        cx.emit(Jump {
            within: Some(panels),
            opening,
        });
    }
}

/// Keep the subscription: dropping it stops the panel following.
pub fn follow_jumps<T: 'static>(
    state: &AppState,
    jump: fn(&mut T, &mut Context<T>),
    cx: &mut Context<T>,
) -> Subscription {
    follow_jumps_opening(state, jump, jump, cx)
}

/// [`follow_jumps`] for a panel that glides or leaves a visible row where it is. `open` runs
/// when the jump also brings the panel on screen, and puts the track in place by its first frame.
pub fn follow_jumps_opening<T: 'static>(
    state: &AppState,
    jump: fn(&mut T, &mut Context<T>),
    open: fn(&mut T, &mut Context<T>),
    cx: &mut Context<T>,
) -> Subscription {
    let own = cx.entity_id();

    cx.subscribe(&state.jumps, move |this, _, event: &Jump, cx| {
        if event
            .within
            .as_ref()
            .is_some_and(|panels| !panels.contains(&own))
        {
            return;
        }

        match event.opening {
            true => open(this, cx),
            false => jump(this, cx),
        }
    })
}

pub fn jump_button<T: 'static>(
    tooltip: impl Into<SharedString>,
    jump: fn(&mut T, &mut Context<T>),
    cx: &mut Context<T>,
) -> Button {
    Button::new("jump-to-playing")
        .icon(Icon::default().path(icons::LOCATE))
        .tooltip(tooltip)
        .on_click(cx.listener(move |this, _, _, cx| jump(this, cx)))
}

pub fn focus_panel_named(
    hosts: &Entity<TabHosts>,
    name: &str,
    window: &mut Window,
    cx: &mut App,
) -> bool {
    let groups = hosts.read(cx).hosts.clone();
    for tabs in groups {
        let Some(tabs) = tabs.upgrade() else { continue };
        let target = tabs
            .read(cx)
            .panels()
            .iter()
            .find(|panel| panel.panel_name(cx) == name && panel.visible(cx))
            .cloned();
        if let Some(panel) = target {
            tabs.update(cx, |tabs, cx| tabs.focus_panel(&panel, window, cx));
            return true;
        }
    }
    false
}

pub fn icon_control_fading<V: 'static>(
    icon: &'static str,
    color: Rgba,
    tip: impl Into<Tip>,
    fade: Option<FadeView>,
    outro: Option<f32>,
    on_click: impl Fn(&mut V, &mut Context<V>) + 'static,
    cx: &mut Context<V>,
) -> Stateful<Div> {
    icon_control_sized(icon, px(16.), color, tip, on_click, cx)
        .when_some(fade, |d, fade| {
            let wash = palette::alpha(palette::accent(), 0x66);
            let clear = palette::alpha(palette::accent(), 0x00);
            let at = fade.progress();
            d.bg(linear_gradient(
                if fade.back { 270. } else { 90. },
                linear_color_stop(wash, (at - EDGE).max(0.0)),
                linear_color_stop(clear, (at + EDGE).min(1.0)),
            ))
        })
        .when_some(outro, |d, strength| {
            d.bg(palette::alpha(
                palette::accent(),
                (0x99 as f32 * strength) as u8,
            ))
        })
}

const EDGE: f32 = 0.2;

pub fn ab_fractions(ab: AbState, duration_secs: Option<f64>) -> Option<(f32, Option<f32>)> {
    let duration = duration_secs.filter(|d| *d > 0.0)?;
    let frac = |secs: f64| (secs / duration) as f32;
    match ab {
        AbState::Off => None,
        AbState::ASet(a) => Some((frac(a), None)),
        AbState::Looping(a, b) => Some((frac(a), Some(frac(b)))),
    }
}

pub fn paint_ab(
    ab: Option<(f32, Option<f32>)>,
    weight: f32,
    bounds: Bounds<Pixels>,
    window: &mut Window,
) {
    let Some((a, b)) = ab else {
        return;
    };
    let w = f32::from(bounds.size.width);
    let h = f32::from(bounds.size.height);
    if w <= 0.0 || h <= 0.0 {
        return;
    }
    let level = |max: u8| (max as f32 * weight.clamp(0.0, 1.0)) as u8;
    let a_x = a.clamp(0.0, 1.0) * w;
    if let Some(b) = b {
        let b_x = b.clamp(0.0, 1.0) * w;
        let wash = level(AB_WASH);
        if wash > 0 && b_x > a_x {
            window.paint_quad(fill(
                Bounds::new(
                    point(bounds.origin.x + px(a_x), bounds.origin.y),
                    size(px(b_x - a_x), px(h)),
                ),
                palette::alpha(palette::accent(), wash),
            ));
        }
    }
    let line = level(AB_LINE);
    if line == 0 {
        return;
    }
    for x in [Some(a_x), b.map(|b| b.clamp(0.0, 1.0) * w)]
        .into_iter()
        .flatten()
    {
        window.paint_quad(fill(
            Bounds::new(
                point(bounds.origin.x + px(x - AB_LINE_W / 2.0), bounds.origin.y),
                size(px(AB_LINE_W), px(h)),
            ),
            palette::alpha(palette::accent(), line),
        ));
    }
}

const AB_WASH: u8 = 0x30;
const AB_LINE: u8 = 0xcc;

const AB_LINE_W: f32 = 1.5;

pub fn seek_fraction(player: &Entity<Player>, fraction: f32, cx: &App) {
    let player = player.read(cx);
    let Some(now) = player.now_playing() else {
        return;
    };
    let Some(duration) = now.duration_secs else {
        return;
    };
    player.seek_to(fraction as f64 * duration);
}

pub fn seek_hover<V: 'static>(
    scrub: &ScrubState,
    duration: f64,
    cx: &mut Context<V>,
) -> Stateful<Div> {
    let moved = scrub.clone();
    let left = scrub.clone();
    let hover = scrub.hover();
    div()
        .id("seek-hover")
        .absolute()
        .inset_0()
        .cursor_pointer()
        .on_mouse_move(cx.listener(move |_, event: &MouseMoveEvent, _, cx| {
            if moved.set_hover(moved.fraction(event.position.x)) {
                cx.notify();
            }
        }))
        .on_hover(cx.listener(move |_, hovered: &bool, _, cx| {
            if !hovered && left.set_hover(None) {
                cx.notify();
            }
        }))
        .when_some(hover, |d, fraction| {
            d.child(hover_pill(
                scrub,
                fraction,
                fmt_time(fraction as f64 * duration),
            ))
        })
}

const PILL_INSIDE_MIN_H: f32 = 56.0;

const PILL_ROOM: f32 = 36.0;

const POINTER_DROP: Pixels = px(24.);

#[derive(Clone, Copy, Debug, PartialEq)]
enum PillSide {
    Inside,
    Above,
    Below,
}

fn pill_side(strip: Option<Bounds<Pixels>>, scale: f32) -> PillSide {
    let Some(strip) = strip else {
        return PillSide::Inside;
    };

    if strip.size.height >= px(PILL_INSIDE_MIN_H * scale) {
        PillSide::Inside
    } else if strip.origin.y >= px(PILL_ROOM * scale) {
        PillSide::Above
    } else {
        PillSide::Below
    }
}

pub fn hover_pill(scrub: &ScrubState, fraction: f32, text: String) -> AnyElement {
    let column = div()
        .absolute()
        .left(relative(fraction))
        .w_0()
        .flex()
        .flex_col()
        .items_center()
        .child(
            div()
                .flex_none()
                .whitespace_nowrap()
                .px(tokens::SPACE_SM)
                .py(px(2.))
                .rounded(tokens::RADIUS)
                .bg(palette::bg_menu_opaque())
                .border_1()
                .border_color(palette::border())
                .text_sm()
                .text_color(palette::text())
                .child(text),
        );

    match pill_side(scrub.bounds(), palette::row_scale()) {
        PillSide::Inside => column.top(tokens::SPACE_XS).into_any_element(),

        PillSide::Above => {
            deferred(column.bottom(relative(1.)).pb(tokens::SPACE_XS)).into_any_element()
        }

        PillSide::Below => deferred(column.top(relative(1.)).pt(POINTER_DROP)).into_any_element(),
    }
}

/// The tab bar only repaints when the tab panel itself is notified.
pub fn refresh_tab_panel(tab_panel: &Option<WeakEntity<TabPanel>>, cx: &mut App) {
    if let Some(tabs) = tab_panel.as_ref().and_then(|tabs| tabs.upgrade()) {
        tabs.update(cx, |_, cx| cx.notify());
    }
}

/// Whether a panel draws its own header row, where its title suffix would otherwise sit in the
/// tab strip. It draws none while the strip carries it: as one of two or more tabs, or as the
/// strip lead of an arrangement that is such a tab. Any other hosted panel draws its own.
pub fn draws_own_header(
    tab_panel: &Option<WeakEntity<TabPanel>>,
    panel: EntityId,
    cx: &App,
) -> bool {
    tab_panel
        .as_ref()
        .and_then(|tabs| tabs.upgrade())
        .is_none_or(|tabs| !tabs.read(cx).strip_carries(panel, cx))
}

pub fn config_from_info<C: Default + serde::de::DeserializeOwned>(info: &PanelInfo) -> C {
    let PanelInfo::Panel(value) = info else {
        return C::default();
    };

    serde_json::from_value(value.clone()).unwrap_or_else(|e| {
        log::warn!(
            "panel config: {} did not decode, using defaults: {e}",
            std::any::type_name::<C>()
        );
        C::default()
    })
}

/// Cross-window drags can't bring a panel home: a held button pins pointer events to its window,
/// and Wayland hides window positions.
pub fn dock_back_item(menu: PopupMenu, panel: Arc<dyn PanelView>, state: AppState) -> PopupMenu {
    let hosts = state.tab_hosts.clone();
    menu.item(
        PopupMenuItem::new(rox_i18n::t!("panel-dock-back"))
            .icon(Icon::default().path(icons::EXTERNAL_LINK))
            .on_click(move |_, window, cx| {
                // The last group to report can be a strip too thin to show a panel.
                let hosts = hosts.read(cx);
                let tabs = TabPanel::largest(hosts.groups(), cx).or_else(|| hosts.last_live(cx));
                match tabs {
                    Some(tabs) => tabs.update(cx, |tabs, cx| {
                        tabs.add_panel(panel.clone(), window, cx);
                    }),

                    None => crate::openers::dock_back_home(panel.clone(), cx),
                }
                // Out of the list first, or the window's release reads as the panel being closed.
                let id = window.window_handle().window_id().as_u64();
                PANEL_WINDOWS.write().unwrap().remove(&id);
                window.remove_window();
            }),
    )
}

thread_local! {
    static HOSTED_MENU: std::cell::Cell<Option<gpui::EntityId>> = const { std::cell::Cell::new(None) };
}

/// Held while an arrangement's child builds its menu outside any tab group, as in a pop-out.
pub struct HostedMenu(Option<gpui::EntityId>);

impl HostedMenu {
    pub fn enter(child: gpui::EntityId) -> HostedMenu {
        HostedMenu(HOSTED_MENU.replace(Some(child)))
    }
}

impl Drop for HostedMenu {
    fn drop(&mut self) {
        HOSTED_MENU.set(self.0);
    }
}

thread_local! {
    static INSPECTED: std::cell::RefCell<Option<(gpui::EntityId, Vec<gpui::EntityId>)>> =
        const { std::cell::RefCell::new(None) };
}

/// Whether `panel` sits on the canvas whose inspector is open. Its deferred controls would
/// paint over the inspector, since every deferred draw lands after the plain tree.
pub fn under_inspector(panel: gpui::EntityId) -> bool {
    INSPECTED.with_borrow(|held| {
        held.as_ref()
            .is_some_and(|(_, panels)| panels.contains(&panel))
    })
}

/// Returns the panels whose answer changed, which want a notify.
pub fn cover_with_inspector(
    canvas: gpui::EntityId,
    panels: Vec<gpui::EntityId>,
) -> Vec<gpui::EntityId> {
    INSPECTED.with_borrow_mut(|held| {
        let was = held.take().map(|(_, ids)| ids).unwrap_or_default();
        let changed = was
            .iter()
            .filter(|id| !panels.contains(id))
            .chain(panels.iter().filter(|id| !was.contains(id)))
            .copied()
            .collect();

        *held = Some((canvas, panels));
        changed
    })
}

/// Only the canvas that set the cover takes it off, so one handing the inspector to another
/// leaves the newcomer's in place.
pub fn uncover_inspector(canvas: gpui::EntityId) -> Vec<gpui::EntityId> {
    INSPECTED.with_borrow_mut(|held| {
        if held.as_ref().is_some_and(|(owner, _)| *owner == canvas) {
            held.take().map(|(_, ids)| ids).unwrap_or_default()
        } else {
            Vec::new()
        }
    })
}

pub fn popout_item<P: Panel>(
    menu: PopupMenu,
    panel: &Entity<P>,
    tab_panel: Option<WeakEntity<TabPanel>>,
    state: AppState,
    window: &Window,
) -> PopupMenu {
    // A child's slot is its home, so Dock Back would leave it in two places at once.
    let hosted = HOSTED_MENU.get() == Some(panel.entity_id());
    let tabs = match tab_panel.clone() {
        Some(tabs) => tabs,
        None if hosted => WeakEntity::new_invalid(),
        None if dock_back_offered(window) => {
            return dock_back_item(menu, Arc::new(panel.clone()), state);
        }
        None => return menu,
    };
    if !settings::design_mode() {
        return menu;
    }
    let pop_panel = panel.clone();
    let pop_tabs = tab_panel;
    let menu = menu.item(
        PopupMenuItem::new(rox_i18n::t!("panel-pop-out"))
            .icon(Icon::default().path(icons::EXTERNAL_LINK))
            .on_click(move |_, window, cx| {
                // A hosted panel's tab group is its arrangement's, which doesn't hold it.
                let id = pop_panel.entity_id();
                if crate::openers::hosted_by_composite(id, cx) {
                    if crate::openers::release_hosted(id, window, cx) {
                        pop_out_view(Arc::new(pop_panel.clone()), state.clone(), cx);
                    }
                    return;
                }
                pop_out(
                    pop_panel.clone(),
                    pop_tabs.clone(),
                    state.clone(),
                    window,
                    cx,
                );
            }),
    );
    let panel = panel.clone();
    menu.item(
        PopupMenuItem::new(rox_i18n::t!("panel-close"))
            .icon(Icon::default().path(icons::CLOSE))
            .on_click(move |_, window, cx| {
                if panel.read(cx).locked(cx) {
                    let view: Arc<dyn PanelView> = Arc::new(panel.clone());
                    crate::openers::confirm_close_locked(view, tabs.clone(), window, cx);
                    return;
                }
                if crate::openers::hosted_by_composite(panel.entity_id(), cx) {
                    crate::openers::close_hosted(panel.entity_id(), window, cx);
                    return;
                }
                let Some(tabs) = tabs.upgrade() else {
                    return;
                };
                tabs.update(cx, |tabs, cx| {
                    tabs.remove_panel(Arc::new(panel.clone()), window, cx);
                });
            }),
    )
}

pub fn duplicate_item<P: PanelSettings>(
    menu: PopupMenu,
    panel: &Entity<P>,
    tab_panel: Option<WeakEntity<TabPanel>>,
    make: impl Fn(&Entity<P>, &mut Window, &mut Context<P>) -> P + 'static,
) -> PopupMenu {
    if tab_panel.is_none() || !settings::design_mode() {
        return menu;
    }
    let weak = panel.downgrade();
    menu.item(
        PopupMenuItem::new(rox_i18n::t!("panel-duplicate"))
            .icon(Icon::default().path(icons::COPY))
            .on_click(move |_, window, cx| {
                let Some(this) = weak.upgrade() else { return };
                let Some(tabs) = tab_panel.clone().and_then(|tabs| tabs.upgrade()) else {
                    return;
                };
                let dup = cx.new(|cx| make(&this, window, cx));
                // A copy sends nothing until it's switched on, under a key of its own.
                dup.update(cx, |dup, _| dup.chrome_mut().send = None);
                tabs.update(cx, |tabs, cx| tabs.add_panel(Arc::new(dup), window, cx));
            }),
    )
}

pub fn reveal_item(menu: PopupMenu, state: AppState, id: Option<i64>) -> PopupMenu {
    let Some(id) = id else {
        return menu;
    };
    menu.item(
        PopupMenuItem::new(rox_i18n::t!("panel-reveal-in-browser"))
            .icon(Icon::default().path(icons::FOLDER))
            .on_click(move |_, _, cx| {
                let path = state
                    .library
                    .read(cx)
                    .paths_for(&[id])
                    .ok()
                    .and_then(|mut paths| paths.pop());
                if let Some(path) = path {
                    rox_core::desktop::reveal_path(cx, "panel: reveal item", &path);
                }
            }),
    )
}

/// A cue track's file is the whole disc, so trashing one track would take the whole image.
pub fn trashable(state: &AppState, ids: &[i64], cx: &App) -> bool {
    let library = state.library.read(cx);

    !ids.is_empty()
        && library.local_ids(ids).len() == ids.len()
        && library
            .keys_for(ids)
            .is_ok_and(|keys| keys.len() == ids.len() && keys.iter().all(|key| key.sub == 0))
}

pub fn trash_item(menu: PopupMenu, state: AppState, ids: Vec<i64>, cx: &App) -> PopupMenu {
    if !trashable(&state, &ids, cx) {
        return menu;
    }

    menu.separator().item(
        PopupMenuItem::new(rox_i18n::t!("panel-move-to-trash"))
            .icon(Icon::default().path(icons::TRASH))
            .on_click(move |_, _, cx| {
                crate::openers::trash_tracks(state.clone(), ids.clone(), cx);
            }),
    )
}

pub fn plugin_item(key: &rox_library::cue::TrackKey) -> Option<(String, String)> {
    (key.origin() == rox_library::cue::Origin::Plugin).then(|| {
        (
            key.source.to_string(),
            key.path.to_string_lossy().into_owned(),
        )
    })
}

pub fn link_items(menu: PopupMenu, source: &str, item: String) -> PopupMenu {
    if !rox_services::plugins::has_links(source) {
        return menu;
    }

    let (open_source, open_item) = (source.to_string(), item.clone());
    let (copy_source, copy_item) = (source.to_string(), item);

    menu.item(
        PopupMenuItem::new(rox_i18n::t!("panel-open-in-browser"))
            .icon(Icon::default().path(icons::EXTERNAL_LINK))
            .on_click(move |_, window, cx| {
                let origin = window.window_handle();
                follow_link(open_source.clone(), open_item.clone(), true, origin, cx);
            }),
    )
    .item(
        PopupMenuItem::new(rox_i18n::t!("panel-copy-link"))
            .icon(Icon::default().path(icons::LINK))
            .on_click(move |_, window, cx| {
                let origin = window.window_handle();
                follow_link(copy_source.clone(), copy_item.clone(), false, origin, cx);
            }),
    )
}

/// The URL comes from a plugin, so it only reaches the browser or clipboard, and only http(s).
fn follow_link(source: String, item: String, open: bool, origin: AnyWindowHandle, cx: &mut App) {
    let task = rox_services::plugins::link(&source, item.clone(), cx);

    cx.spawn(async move |cx| {
        let answer = task.await;

        cx.update(|cx| match answer {
            Ok(Some(url)) if open => rox_core::desktop::open_url(cx, "panel: open link", &url),

            Ok(Some(url)) => {
                cx.write_to_clipboard(ClipboardItem::new_string(url));
                toast::copied().post(origin, cx);
            }

            Ok(None) => {
                log::info!("{source}: {item} has no link");
                Toast::new(Tone::Info, rox_i18n::t!("panel-link-missing")).post(origin, cx);
            }

            Err(e) => {
                log::warn!("{source}: link for {item}: {e}");
                Toast::new(Tone::Bad, e)
                    .title(rox_i18n::t!("panel-link-failed"))
                    .post(origin, cx);
            }
        })
        .ok();
    })
    .detach();
}

#[derive(Clone)]
pub struct CopyText {
    pub path: PathBuf,
    pub title: String,
    pub artist: String,
    pub album: String,
}

impl CopyText {
    pub fn from_key(key: &rox_library::cue::TrackKey, library: &Library) -> Self {
        CopyText::from_tags(key, library.meta_for_key(key).as_ref())
    }

    /// What the listen recorded, which for a station is the song and not the station.
    pub fn from_listen(row: &rox_library::listens::TrackPlays) -> Self {
        CopyText {
            path: PathBuf::from(&row.path),
            title: row.title.clone(),
            artist: row.artist.clone(),
            album: row.album.clone(),
        }
    }

    pub fn playing(state: &AppState, cx: &App) -> Option<Self> {
        let player = state.player.read(cx);
        let key = player.now_playing()?.key;
        let meta = player.now_meta(state.library.read(cx));

        Some(CopyText::from_tags(&key, meta.as_ref()))
    }

    /// As the Copy menu words it. Whichever half is there stands alone.
    pub fn artist_and_title(&self) -> String {
        artist_and_title(self)
    }

    fn from_tags(
        key: &rox_library::cue::TrackKey,
        meta: Option<&rox_library::store::TrackMeta>,
    ) -> Self {
        CopyText {
            path: key.path.clone(),
            title: meta.map(|m| m.title.clone()).unwrap_or_default(),
            artist: meta.map(|m| m.artist.clone()).unwrap_or_default(),
            album: meta.map(|m| m.album.clone()).unwrap_or_default(),
        }
    }
}

pub type CopyResolver = Rc<dyn Fn(&App) -> Vec<CopyText>>;

type CopyPick = fn(&CopyText) -> String;

#[derive(Clone, Copy, PartialEq)]
enum Lines {
    PerRow,
    /// An album's tracks all say the same artist and album, so a line is written once.
    Once,
}

type Pick = (SharedString, &'static str, CopyPick, Lines);

/// What a pick puts on the clipboard for the rows it's given.
fn copy_lines(pick: CopyPick, lines: Lines, texts: &[CopyText]) -> Vec<String> {
    let mut out: Vec<String> = texts
        .iter()
        .map(pick)
        .filter(|line| !line.is_empty())
        .collect();

    if lines == Lines::Once {
        let mut seen = HashSet::new();
        out.retain(|line| seen.insert(line.clone()));
    }

    out
}

fn copy_picks() -> Vec<Pick> {
    vec![
        (
            rox_i18n::t!("panel-copy-title"),
            icons::FILE_TEXT,
            |t| t.title.clone(),
            Lines::PerRow,
        ),
        (
            rox_i18n::t!("panel-copy-artist"),
            icons::MIC,
            |t| t.artist.clone(),
            Lines::PerRow,
        ),
        (
            rox_i18n::t!("panel-copy-album"),
            icons::DISC,
            |t| t.album.clone(),
            Lines::PerRow,
        ),
        (
            rox_i18n::t!("panel-copy-artist-album"),
            icons::DISC,
            artist_and_album,
            Lines::Once,
        ),
        (
            rox_i18n::t!("panel-copy-artist-title"),
            icons::MUSIC,
            artist_and_title,
            Lines::PerRow,
        ),
        (
            rox_i18n::t!("panel-copy-filename"),
            icons::FILE_TEXT,
            |t| {
                t.path
                    .file_name()
                    .map(|name| name.to_string_lossy().into_owned())
                    .unwrap_or_default()
            },
            Lines::PerRow,
        ),
        (
            rox_i18n::t!("panel-copy-path"),
            icons::FOLDER,
            |t| t.path.to_string_lossy().into_owned(),
            Lines::PerRow,
        ),
    ]
}

fn artist_and_album(text: &CopyText) -> String {
    joined(&text.artist, &text.album)
}

fn artist_and_title(text: &CopyText) -> String {
    joined(&text.artist, &text.title)
}

/// Whichever half is there stands alone, so no line starts or ends on the hyphen.
fn joined(first: &str, second: &str) -> String {
    [first, second]
        .into_iter()
        .filter(|part| !part.is_empty())
        .collect::<Vec<_>>()
        .join(" - ")
}

pub fn copy_submenu(
    menu: PopupMenu,
    window: &mut Window,
    cx: &mut App,
    resolve: CopyResolver,
) -> PopupMenu {
    picks_submenu(menu, window, cx, resolve, copy_picks())
}

/// For rows that hold their own text, like a listen's snapshot. A pick none of them fills, a
/// path for a song rox never had, is left out.
pub fn copy_texts_submenu(
    menu: PopupMenu,
    window: &mut Window,
    cx: &mut App,
    texts: Vec<CopyText>,
) -> PopupMenu {
    let picks: Vec<_> = copy_picks()
        .into_iter()
        .filter(|(_, _, pick, _)| texts.iter().any(|text| !pick(text).is_empty()))
        .collect();

    if picks.is_empty() {
        return menu;
    }

    picks_submenu(menu, window, cx, Rc::new(move |_| texts.clone()), picks)
}

fn picks_submenu(
    menu: PopupMenu,
    window: &mut Window,
    cx: &mut App,
    resolve: CopyResolver,
    picks: Vec<Pick>,
) -> PopupMenu {
    let submenu = PopupMenu::build(window, cx, move |mut submenu, _, _| {
        for (label, icon, pick, lines) in picks.iter().cloned() {
            let resolve = resolve.clone();
            submenu = submenu.item(
                PopupMenuItem::new(label)
                    .icon(Icon::default().path(icon))
                    .on_click(move |_, window, cx| {
                        let lines = copy_lines(pick, lines, &resolve(cx));
                        if !lines.is_empty() {
                            toast::copy(lines.join("\n"), window, cx);
                        }
                    }),
            );
        }
        submenu
    });
    menu.item(
        PopupMenuItem::submenu(rox_i18n::t!("panel-copy"), submenu)
            .icon(Icon::default().path(icons::COPY)),
    )
}

pub fn copy_ids_submenu(
    menu: PopupMenu,
    state: AppState,
    ids: Vec<i64>,
    window: &mut Window,
    cx: &mut App,
) -> PopupMenu {
    if ids.is_empty() {
        return menu;
    }
    copy_submenu(
        menu,
        window,
        cx,
        Rc::new(move |cx: &App| {
            let library = state.library.read(cx);
            library
                .keys_for(&ids)
                .unwrap_or_default()
                .iter()
                .map(|key| CopyText::from_key(key, library))
                .collect()
        }),
    )
}

/// The tracks to play all of `rows` with, which are in the order they play in. More than a queue
/// holds is cut to the first ones, or with shuffle on to a pick from all of them.
pub fn whole_ids(state: &AppState, rows: &[u32], cx: &App) -> Vec<i64> {
    picked_ids(state, rows, whole_pick::pick, cx)
}

/// As [`whole_ids`] for the tracks of a genre, which come as shuffled albums with shuffle off.
pub fn genre_ids(state: &AppState, rows: &[u32], cx: &App) -> Vec<i64> {
    // Two genres played together can share a track.
    let mut seen = std::collections::HashSet::new();
    let rows: Vec<u32> = rows
        .iter()
        .copied()
        .filter(|row| seen.insert(*row))
        .collect();

    picked_ids(state, &rows, whole_pick::pick_genre, cx)
}

fn picked_ids(
    state: &AppState,
    rows: &[u32],
    pick: fn(
        &rox_library::projection::Projection,
        &[u32],
        Option<rox_core::settings::ShuffleMode>,
        usize,
    ) -> Vec<u32>,
    cx: &App,
) -> Vec<i64> {
    let library = state.library.read(cx);
    let Some(projection) = library.projection() else {
        return Vec::new();
    };
    let player = state.player.read(cx);
    let shuffle = player.shuffle().then(|| player.shuffle_mode());

    let picked = match player.shuffles_medleys() {
        true => whole_pick::pick_medleys(projection, rows, QUEUE_CAP),
        false => pick(projection, rows, shuffle, QUEUE_CAP),
    };
    picked
        .into_iter()
        .map(|row| projection.db_id[row as usize])
        .collect()
}

/// `ids` shuffled, up to what a queue holds, for a play that's shuffled whatever the player's own
/// shuffle is. The one at `first` leads. Keep Groupings Together applies to it as well.
pub fn shuffled_ids(
    state: &AppState,
    mut ids: Vec<i64>,
    first: Option<usize>,
    cx: &App,
) -> Vec<i64> {
    let library = state.library.read(cx);
    if state.player.read(cx).keep_groupings()
        && let Some(projection) = library.projection()
        && let Some(rows) = ids
            .iter()
            .map(|&id| library.row_of(id))
            .collect::<Option<Vec<u32>>>()
    {
        return whole_pick::shuffled(projection, &rows, first, QUEUE_CAP)
            .into_iter()
            .map(|row| projection.db_id[row as usize])
            .collect();
    }

    if let Some(first) = first {
        ids.swap(0, first);
    }
    shuffle_slice(&mut ids[usize::from(first.is_some())..]);
    ids.truncate(QUEUE_CAP);
    ids
}

/// A person's own add, so one that holds part of a grouping may ask.
pub fn queue_tracks(state: &AppState, ids: &[i64], next: bool, cx: &mut App) {
    grouping_adds::queue_ids(state, ids, next, cx);
}

pub fn playlist_item(
    menu: PopupMenu,
    state: AppState,
    ids: Vec<i64>,
    window: &mut Window,
    cx: &mut App,
) -> PopupMenu {
    let with_ids: WithIds = Rc::new(move |then: Then, cx: &mut App| then(ids.clone(), cx));

    playlist_item_deferred(menu, state, with_ids, window, cx)
}

pub type WithIds = Rc<dyn Fn(Then, &mut App)>;

pub type Then = Box<dyn FnOnce(Vec<i64>, &mut App)>;

pub fn playlist_item_deferred(
    menu: PopupMenu,
    state: AppState,
    with_ids: WithIds,
    window: &mut Window,
    cx: &mut App,
) -> PopupMenu {
    let submenu = PopupMenu::build(window, cx, move |mut submenu, _window, cx| {
        let new_state = state.clone();
        let new_ids = with_ids.clone();
        submenu = submenu.item(
            PopupMenuItem::new(rox_i18n::t!("panel-new-playlist"))
                .icon(Icon::default().path(icons::PLUS))
                .on_click(move |_, _, cx| {
                    let state = new_state.clone();
                    new_ids(
                        Box::new(move |ids, cx| {
                            let made = state.clone();
                            grouping_adds::playlist_ids(
                                &state,
                                ids,
                                None,
                                move |ids, cx| crate::openers::playlist_create(made, ids, cx),
                                cx,
                            );
                        }),
                        cx,
                    );
                }),
        );

        // A service's playlist is offered when its tracks can change from rox. One that only
        // takes its own source's tracks refuses others with a status line.
        let library = state.library.read(cx);
        let playlists: Vec<_> = library
            .playlists()
            .into_iter()
            .filter(|playlist| playlist.kind == rox_library::playlists::PlaylistKind::Static)
            .filter(|playlist| {
                playlist.source.is_none()
                    || library
                        .mirror_edits(playlist.id)
                        .is_some_and(|edits| edits.items)
            })
            .collect();
        if !playlists.is_empty() {
            submenu = submenu.separator();
        }

        let folders = library.playlist_folders();
        for playlist in playlists {
            let label = folders.playlist_path(playlist.id, &playlist.name);
            let add_state = state.clone();
            let add_ids = with_ids.clone();
            let id = playlist.id;
            let icon = playlist.source.as_deref().map(|source| {
                rox_services::plugins::icon(source).unwrap_or_else(|| icons::PLUG.into())
            });
            let item = PopupMenuItem::new(SharedString::from(label)).on_click(move |_, _, cx| {
                let state = add_state.clone();
                add_ids(
                    Box::new(move |ids, cx| {
                        grouping_adds::add_to_playlist(&state, id, ids, cx);
                    }),
                    cx,
                );
            });
            submenu = submenu.item(match icon {
                Some(icon) => item.icon(Icon::default().path(icon)),
                None => item,
            });
        }
        submenu
    });

    menu.item(
        PopupMenuItem::submenu(rox_i18n::t!("panel-add-to-playlist"), submenu)
            .icon(Icon::default().path(icons::LIST_MUSIC)),
    )
}

pub fn track_actions(
    menu: PopupMenu,
    state: AppState,
    ids: Vec<i64>,
    play_label: impl Into<SharedString>,
    window: &mut Window,
    cx: &mut App,
    on_play: impl Fn(&mut Window, &mut App) + 'static,
) -> PopupMenu {
    let extras = Extras::default();
    track_actions_with(menu, state, ids, play_label, extras, window, cx, on_play)
}

#[derive(Default)]
pub struct Extras {
    pub after_next: Option<PopupMenuItem>,
    pub go_to: Option<PopupMenuItem>,
    pub plugin: Vec<PopupMenuItem>,
    /// Copies this text in place of the tracks' tags. A station's listens share its id, so only
    /// the row knows which song played.
    pub copy: Option<Vec<CopyText>>,
    /// The artist Show Artist opens, for a menu on an artist's own tile. Without one it's the
    /// artist the tracks share.
    pub artist: Option<String>,
    /// What the view with this menu shows already, so the menu doesn't offer it.
    pub showing: Option<Pin>,
    /// The genre Show Genre opens, for a menu on a genre's own row or tile. Without one it's
    /// those the tracks share.
    pub genre: Option<String>,
    /// The genre whose page has this menu, which it doesn't offer.
    pub showing_genre: Option<String>,
    /// For a view that opens an album or artist as a page of its own, whatever the workspace
    /// filters.
    pub pages: bool,
}

#[allow(clippy::too_many_arguments)]
pub fn track_actions_with(
    menu: PopupMenu,
    state: AppState,
    ids: Vec<i64>,
    play_label: impl Into<SharedString>,
    extras: Extras,
    window: &mut Window,
    cx: &mut App,
    on_play: impl Fn(&mut Window, &mut App) + 'static,
) -> PopupMenu {
    let play = (play_label.into(), Box::new(on_play) as OnPlay);
    track_actions_erased(menu, state, ids, play, extras, window, cx)
}

type OnPlay = Box<dyn Fn(&mut Window, &mut App)>;

// The menu body takes its caller's play row already boxed, so it compiles once.
fn track_actions_erased(
    menu: PopupMenu,
    state: AppState,
    ids: Vec<i64>,
    (play_label, on_play): (SharedString, OnPlay),
    extras: Extras,
    window: &mut Window,
    cx: &mut App,
) -> PopupMenu {
    let files = state.library.read(cx).local_ids(&ids);
    let reveal = files.first().copied();
    let mark_ids = ids.clone();
    let mark_state = state.clone();
    let tag_ids = files.clone();
    let tag_state = state.clone();
    let cover_state = state.clone();
    let cover_ids = files.clone();
    let rename_ids = files.clone();
    let rename_state = state.clone();
    let convert_ids = files.clone();
    let convert_state = state.clone();
    let next_state = state.clone();
    let next_ids = ids.clone();
    let queue_state = state.clone();
    let queue_ids = ids.clone();
    let playlist_state = state.clone();
    let playlist_ids = ids.clone();
    let menu = menu
        .item(
            PopupMenuItem::new(play_label)
                .icon(Icon::default().path(icons::PLAY))
                .on_click(move |_, window, cx| on_play(window, cx)),
        )
        .item(
            PopupMenuItem::new(rox_i18n::t!("panel-play-next"))
                .icon(Icon::default().path(icons::SKIP_FORWARD))
                .on_click(move |_, _, cx| {
                    queue_tracks(&next_state, &next_ids, true, cx);
                }),
        )
        .when_some(extras.after_next, |menu, item| menu.item(item))
        .item(
            PopupMenuItem::new(rox_i18n::t!("panel-add-to-queue"))
                .icon(Icon::default().path(icons::LIST_MUSIC))
                .on_click(move |_, _, cx| {
                    queue_tracks(&queue_state, &queue_ids, false, cx);
                }),
        );
    let favourites = state.library.read(cx).favourite_ids();
    let all_fav = !ids.is_empty() && ids.iter().all(|id| favourites.contains(id));
    let fav_state = state.clone();
    let fav_ids = ids.clone();
    let (fav_label, fav_icon) = if all_fav {
        (rox_i18n::t!("panel-favourite-remove"), icons::HEART_FILLED)
    } else {
        (rox_i18n::t!("panel-favourite-add"), icons::HEART)
    };
    let menu = menu.item(
        PopupMenuItem::new(fav_label)
            .icon(Icon::default().path(fav_icon))
            .on_click(move |_, _, cx| {
                let ids = fav_ids.clone();
                fav_state
                    .library
                    .update(cx, |library, cx| library.set_favourites(&ids, !all_fav, cx));
            }),
    );
    let menu = playlist_item(menu, playlist_state, playlist_ids, window, cx);
    let menu = show_items(
        menu,
        &state,
        &ids,
        extras.artist,
        extras.showing,
        extras.pages,
        window,
        cx,
    );
    let genres = match extras.genre {
        Some(name) => vec![name],
        None => state.library.read(cx).shared_genres(&ids),
    };
    let menu = genre_item(menu, &state, genres, extras.showing_genre, window, cx);
    let marks = mark_state.library.read(cx).bookmark_count_for(&mark_ids);
    let menu = menu.when(marks > 0, |menu| {
        menu.item(
            PopupMenuItem::new(rox_i18n::t!("panel-remove-bookmarks", count = marks))
                .icon(Icon::default().path(icons::BOOKMARK))
                .on_click(move |_, _, cx| {
                    crate::bookmark_ui::confirm_remove_from_tracks(
                        &mark_state,
                        mark_ids.clone(),
                        marks,
                        cx,
                    );
                }),
        )
    });
    let has_files = !files.is_empty();
    let menu = menu.when(has_files, |menu| {
        menu.item(
            PopupMenuItem::new(rox_i18n::t!("panel-edit-tags"))
                .icon(Icon::default().path(icons::PENCIL))
                .on_click(move |_, _, cx| {
                    crate::openers::tags_editor(tag_state.clone(), tag_ids.clone(), cx);
                }),
        )
        .item(
            PopupMenuItem::new(rox_i18n::t!("panel-edit-cover"))
                .icon(Icon::default().path(icons::IMAGE))
                .on_click(move |_, _, cx| {
                    crate::openers::cover_editor(cover_state.clone(), cover_ids.clone(), cx);
                }),
        )
        .item(
            PopupMenuItem::new(rox_i18n::t!("panel-rename-files"))
                .icon(Icon::default().path(icons::FOLDER))
                .on_click(move |_, _, cx| {
                    crate::openers::rename_dialog(rename_state.clone(), rename_ids.clone(), cx);
                }),
        )
    });
    let menu = if has_files {
        menu.item(
            PopupMenuItem::new(rox_i18n::t!("panel-convert"))
                .icon(Icon::default().path(icons::AUDIO_LINES))
                .on_click(move |_, _, cx| {
                    crate::openers::convert_dialog(convert_state.clone(), convert_ids.clone(), cx);
                }),
        )
    } else {
        menu
    };

    let (can_link, linked) = match ids.len() <= LINK_MAX {
        true => {
            let library = state.library.read(cx);
            (library.can_link(&ids), library.any_linked(&ids))
        }
        false => (false, false),
    };
    // The one linked track clicked, and whether it's the original by choice. None where it's
    // already the original by date, with nothing to change.
    let original = match ids.as_slice() {
        &[id] if linked => {
            let library = state.library.read(cx);
            let chosen = library.original_chosen(id);
            (chosen || library.linked(id).first() != Some(&id)).then_some((id, chosen))
        }
        _ => None,
    };
    let (link_state, link_ids) = (state.clone(), ids.clone());
    let (unlink_state, unlink_ids) = (state.clone(), ids.clone());
    let menu = menu
        .when(can_link, |menu| {
            menu.item(
                PopupMenuItem::new(rox_i18n::t!("panel-link-recordings"))
                    .icon(Icon::default().path(icons::LINK))
                    .on_click(move |_, _, cx| {
                        let ids = link_ids.clone();
                        link_state
                            .library
                            .update(cx, |library, cx| library.link_tracks(&ids, cx));
                    }),
            )
        })
        .when(linked, |menu| {
            menu.item(
                PopupMenuItem::new(rox_i18n::t!("panel-unlink-recording"))
                    .icon(Icon::default().path(icons::LINK))
                    .on_click(move |_, _, cx| {
                        let ids = unlink_ids.clone();
                        unlink_state
                            .library
                            .update(cx, |library, cx| library.unlink_tracks(&ids, cx));
                    }),
            )
        })
        .when_some(original, |menu, (id, chosen)| {
            let label = match chosen {
                true => rox_i18n::t!("panel-auto-original"),
                false => rox_i18n::t!("panel-set-original"),
            };
            let library = state.library.clone();
            menu.item(
                PopupMenuItem::new(label)
                    .icon(Icon::default().path(icons::DISC))
                    .on_click(move |_, _, cx| {
                        library.update(cx, |library, cx| library.choose_original(id, !chosen, cx));
                    }),
            )
        });

    let plugin = match ids.as_slice() {
        [id] => state
            .library
            .read(cx)
            .keys_for(&[*id])
            .ok()
            .and_then(|keys| keys.first().and_then(plugin_item)),
        _ => None,
    };

    let plugin_rows = !extras.plugin.is_empty() || {
        let library = state.library.read(cx);
        library.any_plugin(&ids)
            || library
                .keys_for(&library.plugin_ids(&ids))
                .is_ok_and(|keys| keys.iter().any(|key| plugin_item(key).is_some()))
    };
    let menu = match plugin_rows {
        true => {
            let menu = match &plugin {
                Some((source, item)) => link_items(menu.separator(), source, item.clone()),
                None => menu.separator(),
            };
            let menu = crate::plugin_actions::items(menu, &state, &ids, cx);
            let menu = crate::plugin_library::items(menu, &state, &ids, cx);

            extras
                .plugin
                .into_iter()
                .fold(menu, |menu, item| menu.item(item))
                .separator()
        }

        false => menu,
    };

    let go_to = extras
        .go_to
        .or_else(|| stored_go_to(&state, plugin?, window, cx));

    let menu = match extras.copy {
        Some(texts) => copy_texts_submenu(menu, window, cx, texts),
        None => copy_ids_submenu(menu, state.clone(), ids.clone(), window, cx),
    };
    let menu = menu.when_some(go_to, |menu, item| menu.item(item));
    let menu = reveal_item(menu, state.clone(), reveal);
    trash_item(menu, state, ids, cx)
}

/// The submenu to a plugin item's own album and artists, when the library keeps them.
fn stored_go_to(
    state: &AppState,
    (source, item): (String, String),
    window: &mut Window,
    cx: &mut App,
) -> Option<PopupMenuItem> {
    let db = state.library.read(cx).db_path();
    let stored = rox_services::plugins::stored_go_to(&db, &source, &item)?;

    go_to_submenu(state.clone(), source, stored, window, cx)
}

/// The ways from the track on the cover to its album and artist, and to its cover's editor, as a
/// track's own menu has them, with a separator below. Nothing for a track the library doesn't
/// hold.
pub fn cover_items(
    menu: PopupMenu,
    state: &AppState,
    key: &rox_library::cue::TrackKey,
    window: &mut Window,
    cx: &mut App,
) -> PopupMenu {
    let Some(id) = state.library.read(cx).id_for_key(key) else {
        return menu;
    };
    let go_to = plugin_item(key).and_then(|item| stored_go_to(state, item, window, cx));
    let has_file = !state.library.read(cx).local_ids(&[id]).is_empty();
    let editor_state = state.clone();

    let genres = state.library.read(cx).shared_genres(&[id]);
    let menu = show_items(menu, state, &[id], None, None, false, window, cx);

    genre_item(menu, state, genres, None, window, cx)
        .when_some(go_to, |menu, item| menu.item(item))
        .when(has_file, |menu| {
            menu.item(
                PopupMenuItem::new(rox_i18n::t!("panel-edit-cover"))
                    .icon(Icon::default().path(icons::IMAGE))
                    .on_click(move |_, _, cx| {
                        crate::openers::cover_editor(editor_state.clone(), vec![id], cx);
                    }),
            )
        })
        .separator()
}

/// "Show Album" and "Show Artist", or "Filter Album" and "Filter Artist" where the click filters
/// the workspace. Several artists go in a submenu. Each is left out when the tracks share none and
/// where the view is `showing` it already. `pages` is for a view that opens the page itself.
#[allow(clippy::too_many_arguments)]
fn show_items(
    menu: PopupMenu,
    state: &AppState,
    ids: &[i64],
    artist: Option<String>,
    showing: Option<Pin>,
    pages: bool,
    window: &mut Window,
    cx: &mut App,
) -> PopupMenu {
    let filters = !pages && crate::query::shared_query::filters(&state.query, cx);
    let library = state.library.read(cx);
    let album = library
        .shared_album(ids)
        .map(|(artist, title)| Pin::Album { artist, title })
        .filter(|pin| showing.as_ref() != Some(pin));
    let mut artists = match artist.filter(|name| !name.is_empty()) {
        Some(name) => vec![name],
        None => library.shared_artists(ids),
    };
    artists.retain(|name| !matches!(&showing, Some(Pin::Artist(shown)) if shown == name));

    let menu = menu.when_some(album, |menu, pin| {
        let label = match filters {
            true => rox_i18n::t!("panel-filter-album"),
            false => rox_i18n::t!("panel-show-album"),
        };
        let state = state.clone();

        menu.item(
            PopupMenuItem::new(label)
                .icon(Icon::default().path(icons::DISC))
                .on_click(move |_, window, cx| {
                    crate::openers::show_page(state.clone(), pin.clone(), window, cx)
                }),
        )
    });

    let label = match filters {
        true => rox_i18n::t!("panel-filter-artist"),
        false => rox_i18n::t!("panel-show-artist"),
    };
    let state = state.clone();
    names_item(
        menu,
        label,
        icons::USER,
        artists,
        move |name, window, cx| {
            let pin = Pin::Artist(name.to_string());
            crate::openers::show_page(state.clone(), pin, window, cx)
        },
        window,
        cx,
    )
}

/// "Show Genre", with the names in a submenu when there are several. `showing` is left out.
fn genre_item(
    menu: PopupMenu,
    state: &AppState,
    mut names: Vec<String>,
    showing: Option<String>,
    window: &mut Window,
    cx: &mut App,
) -> PopupMenu {
    names.retain(|name| !name.is_empty() && showing.as_ref() != Some(name));

    let state = state.clone();
    names_item(
        menu,
        rox_i18n::t!("panel-show-genre"),
        icons::TAG,
        names,
        move |name, window, cx| {
            crate::openers::show_genre(state.clone(), name.to_string(), window, cx)
        },
        window,
        cx,
    )
}

/// An item that acts on a name, with the names in a submenu when there are several. No item for
/// none.
pub fn names_item(
    menu: PopupMenu,
    label: SharedString,
    icon: &'static str,
    names: Vec<String>,
    pick: impl Fn(&str, &mut Window, &mut App) + 'static,
    window: &mut Window,
    cx: &mut App,
) -> PopupMenu {
    let pick = Rc::new(pick);
    let item = move |label: SharedString, name: String| {
        let pick = pick.clone();
        PopupMenuItem::new(label).on_click(move |_, window, cx| pick(&name, window, cx))
    };
    let icon = Icon::default().path(icon);

    match names.as_slice() {
        [] => menu,

        [name] => menu.item(item(label, name.clone()).icon(icon)),

        _ => {
            let submenu = PopupMenu::build(window, cx, move |submenu, _, _| {
                names.into_iter().fold(submenu, |submenu, name| {
                    submenu.item(item(name.clone().into(), name))
                })
            });

            menu.item(PopupMenuItem::submenu(label, submenu).icon(icon))
        }
    }
}

fn go_to_submenu(
    state: AppState,
    source: String,
    go_to: rox_services::plugins::GoTo,
    window: &mut Window,
    cx: &mut App,
) -> Option<PopupMenuItem> {
    use rox_services::plugins::Target;

    if go_to.album.is_none() && go_to.artists.is_empty() {
        return None;
    }

    let item = move |label: SharedString, target: Target, state: AppState, source: String| {
        PopupMenuItem::new(label)
            .icon(Icon::default().path(match target.kind {
                Some(rox_services::plugins::NodeKind::Album) => icons::DISC,
                _ => icons::USER,
            }))
            .on_click(move |_, window, cx| {
                crate::openers::go_to_source(
                    state.clone(),
                    source.clone(),
                    target.clone(),
                    window,
                    cx,
                );
            })
    };

    let submenu = PopupMenu::build(window, cx, move |mut submenu, window, cx| {
        if let Some(album) = go_to.album.clone() {
            let label = rox_i18n::t!("source-browser-go-to-album");
            submenu = submenu.item(item(label, album, state.clone(), source.clone()));
        }

        let label = rox_i18n::t!("source-browser-go-to-artist");
        match go_to.artists.as_slice() {
            [] => {}

            [artist] => {
                submenu = submenu.item(item(label, artist.clone(), state.clone(), source.clone()));
            }

            several => {
                let several = several.to_vec();
                let (state, source) = (state.clone(), source.clone());
                let names = PopupMenu::build(window, cx, move |mut names, _, _| {
                    for artist in several {
                        let name = SharedString::from(artist.title.clone());
                        names = names.item(item(name, artist, state.clone(), source.clone()));
                    }
                    names
                });
                submenu = submenu.item(
                    PopupMenuItem::submenu(label, names).icon(Icon::default().path(icons::USER)),
                );
            }
        }

        submenu
    });

    Some(
        PopupMenuItem::submenu(rox_i18n::t!("source-browser-go-to"), submenu)
            .icon(Icon::default().path(icons::ARROW_RIGHT)),
    )
}

pub fn pop_out<P: Panel>(
    panel: Entity<P>,
    tab_panel: Option<WeakEntity<TabPanel>>,
    state: AppState,
    window: &mut Window,
    cx: &mut App,
) {
    if let Some(tabs) = tab_panel.and_then(|tabs| tabs.upgrade()) {
        tabs.update(cx, |tabs, cx| {
            tabs.move_panel_out(Arc::new(panel.clone()), window, cx);
        });
    }
    pop_out_view(Arc::new(panel), state, cx);
}

pub fn pop_out_view(panel: Arc<dyn PanelView>, state: AppState, cx: &mut App) {
    panel_window(panel, state, false, cx);
}

pub fn open_panel_window(panel: Arc<dyn PanelView>, state: AppState, cx: &mut App) {
    panel_window(panel, state, true, cx);
}

static PANEL_WINDOWS: RwLock<BTreeMap<u64, bool>> = RwLock::new(BTreeMap::new());

thread_local! {
    static POPOUTS: std::cell::RefCell<Vec<WeakEntity<PopoutHost>>> = const {
        std::cell::RefCell::new(Vec::new())
    };
}

/// The panels in pop-out windows, each with the state it was popped out with.
pub fn popped_out(cx: &App) -> Vec<(PanelState, AppState)> {
    POPOUTS.with_borrow_mut(|popouts| {
        popouts.retain(|host| host.upgrade().is_some());
        popouts
            .iter()
            .filter_map(WeakEntity::upgrade)
            .map(|host| {
                let host = host.read(cx);
                (host.panel_view.dump(cx), host.state.clone())
            })
            .collect()
    })
}

/// The id of the pop-out window showing `panel`, when one does.
pub fn popout_window(panel: gpui::EntityId, cx: &App) -> Option<u64> {
    POPOUTS.with_borrow(|popouts| {
        popouts
            .iter()
            .filter_map(WeakEntity::upgrade)
            .find_map(|host| {
                let host = host.read(cx);
                (host.panel_view.view().entity_id() == panel).then_some(host.window_id)
            })
    })
}

fn dock_back_offered(window: &Window) -> bool {
    PANEL_WINDOWS
        .read()
        .unwrap()
        .get(&window.window_handle().window_id().as_u64())
        .copied()
        .unwrap_or(false)
}

fn panel_window(panel: Arc<dyn PanelView>, state: AppState, fresh: bool, cx: &mut App) {
    let custom = panel.tab_name(cx);
    let kind = panel.panel_name(cx);
    let title = move || {
        let name = custom.clone().unwrap_or_else(|| display_name(kind).into());
        SharedString::from(format!("rox - {name}"))
    };
    let bounds = Bounds::centered(None, size(px(900.), px(600.)), cx);
    let (bounds, display_id) = crate::windows::child_place(bounds, cx);
    let options = WindowOptions {
        window_bounds: Some(WindowBounds::Windowed(bounds)),
        display_id,
        window_decorations: Some(rox_core::settings::child_window_decorations()),
        titlebar: Some(child_titlebar(title())),
        app_id: Some(rox_core::APP_ID.into()),
        ..Default::default()
    };
    cx.open_window(options, move |window, cx| {
        // Wayland ignores the creation-time title; only set_window_title gets through.
        crate::windows::set_window_title_with(window, title, cx);
        settle_child_chrome(window, cx);

        shader::note_window(window, &state, cx);
        let window_id = window.window_handle().window_id().as_u64();
        PANEL_WINDOWS.write().unwrap().insert(window_id, !fresh);
        let host = cx.new(|cx| {
            cx.on_release(|host: &mut PopoutHost, cx| {
                if PANEL_WINDOWS
                    .write()
                    .unwrap()
                    .remove(&host.window_id)
                    .is_some()
                {
                    let state = host.panel_view.dump(cx);
                    crate::openers::panel_window_closed(state, cx);
                }
            })
            .detach();
            let _backdrop_changed = cx.observe(&state.now_art, |_, _, cx| cx.notify());
            PopoutHost {
                panel_view: panel,
                state,
                backdrop: WindowBackdrop::default(),
                context_menu: None,
                focus: cx.focus_handle(),
                window_id,
                _backdrop_changed,
            }
        });
        host.read(cx).focus.clone().focus(window);
        POPOUTS.with_borrow_mut(|popouts| popouts.push(host.downgrade()));
        let framed = crate::fallback_chrome::wrap(host, cx);
        cx.new(|cx| Root::new(framed, window, cx))
    })
    .expect("failed to open the panel window");
}

pub fn open_child_window<V: 'static + Render>(
    cx: &mut App,
    title: impl Fn() -> SharedString + 'static,
    bounds: Bounds<Pixels>,
    min_size: Option<Size<Pixels>>,
    build: impl FnOnce(&mut Window, &mut App) -> Entity<V> + 'static,
) -> WindowHandle<Root> {
    open_window(cx, title, bounds, min_size, true, build).expect("failed to open child window")
}

pub fn open_fixed_window<V: 'static + Render>(
    cx: &mut App,
    title: impl Fn() -> SharedString + 'static,
    bounds: Bounds<Pixels>,
    build: impl FnOnce(&mut Window, &mut App) -> Entity<V> + 'static,
) -> WindowHandle<Root> {
    try_open_fixed_window(cx, title, bounds, build).expect("failed to open child window")
}

/// For a window whose caller has to outlive a platform that won't open one.
pub fn try_open_fixed_window<V: 'static + Render>(
    cx: &mut App,
    title: impl Fn() -> SharedString + 'static,
    bounds: Bounds<Pixels>,
    build: impl FnOnce(&mut Window, &mut App) -> Entity<V> + 'static,
) -> anyhow::Result<WindowHandle<Root>> {
    open_window(cx, title, bounds, Some(bounds.size), false, build)
}

fn open_window<V: 'static + Render>(
    cx: &mut App,
    title: impl Fn() -> SharedString + 'static,
    bounds: Bounds<Pixels>,
    min_size: Option<Size<Pixels>>,
    resizable: bool,
    build: impl FnOnce(&mut Window, &mut App) -> Entity<V> + 'static,
) -> anyhow::Result<WindowHandle<Root>> {
    let (bounds, display_id) = crate::windows::child_place(bounds, cx);
    // A fixed window's minimum is its own size, which may just have been cut.
    let min_size = min_size.map(|min| min.min(&bounds.size));

    let options = WindowOptions {
        window_bounds: Some(WindowBounds::Windowed(bounds)),
        display_id,
        window_min_size: min_size,
        is_resizable: resizable,
        window_decorations: Some(rox_core::settings::child_window_decorations()),
        titlebar: Some(child_titlebar(title())),
        app_id: Some(rox_core::APP_ID.into()),
        ..Default::default()
    };
    cx.open_window(options, move |window, cx| {
        crate::windows::set_window_title_with(window, title, cx);
        settle_child_chrome(window, cx);
        // Some window managers grant the map and deny the raise, so ask explicitly.
        window.activate_window();
        let view = build(window, cx);
        let framed = crate::fallback_chrome::wrap(view, cx);
        cx.new(|cx| Root::new(framed, window, cx))
    })
}

/// On Windows and macOS the caption follows `appears_transparent`, not `window_decorations`.
fn child_titlebar(title: SharedString) -> TitlebarOptions {
    let bare = matches!(
        rox_core::settings::child_window_decorations(),
        gpui::WindowDecorations::Client
    );

    TitlebarOptions {
        title: Some(crate::windows::clean_title(&title).into()),
        appears_transparent: cfg!(any(target_os = "windows", target_os = "macos")) && bare,
        ..Default::default()
    }
}

fn settle_child_chrome(window: &mut Window, cx: &mut App) {
    window.set_resize_border(rox_core::settings::resize_border());
    window.set_background_appearance(palette::window_appearance(false));

    // macOS still shows traffic lights under a transparent titlebar. Deferred: the style mask
    // change can fire a resize back into the window this closure is building.
    let mode = rox_core::settings::child_window_decorations();
    if cfg!(target_os = "macos") && matches!(mode, gpui::WindowDecorations::Client) {
        let handle = window.window_handle();
        cx.defer(move |cx| {
            handle
                .update(cx, |_, window, _| window.request_decorations(mode))
                .ok();
        });
    }
}

#[derive(Clone, Default, Serialize, Deserialize)]
pub struct PanelChrome {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub title: Option<String>,
    #[serde(default, skip_serializing_if = "PanelTheme::is_empty")]
    pub theme: PanelTheme,
    #[serde(default, skip_serializing_if = "is_false")]
    pub locked: bool,
    #[serde(default, skip_serializing_if = "is_false")]
    pub anchor: bool,
    #[serde(default, skip_serializing_if = "is_false")]
    pub hide_controls: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub max_width: Option<f32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub max_height: Option<f32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub min_width: Option<f32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub min_height: Option<f32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub shader: Option<PanelShader>,
    /// `plugin:<id>` for a panel added from a plugin: how a saved workspace knows its plugins.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub owner: String,
    /// The key to this computer's send settings for the panel (`share`). Stripped wherever a
    /// layout leaves this computer or arrives from elsewhere.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub send: Option<String>,
}

impl PanelChrome {
    pub fn controls_hidden(&self) -> bool {
        self.hide_controls || !settings::design_mode()
    }
}

pub fn chrome_max_size(chrome: &PanelChrome, floor: gpui::Size<Pixels>) -> gpui::Size<Pixels> {
    let min = chrome_min_size(chrome, floor);
    let axis = |cap: Option<f32>, min: Pixels| match cap {
        Some(px_value) => px(px_value).max(min),
        None => Pixels::MAX,
    };
    gpui::size(
        axis(chrome.max_width, min.width),
        axis(chrome.max_height, min.height),
    )
}

pub fn chrome_min_size(chrome: &PanelChrome, floor: gpui::Size<Pixels>) -> gpui::Size<Pixels> {
    let axis = |min: Option<f32>, floor: Pixels| match min {
        Some(px_value) => px(px_value.max(0.)),
        None => floor,
    };
    gpui::size(
        axis(chrome.min_width, floor.width),
        axis(chrome.min_height, floor.height),
    )
}

fn is_false(b: &bool) -> bool {
    !*b
}

pub fn page_label(name: &str) -> SharedString {
    let key = match name {
        "Layout" => "panel-page-layout",
        "View" => "panel-page-view",
        "Content" => "panel-page-content",
        "Source" => "panel-page-source",
        "Bindings" => "panel-page-bindings",
        "Emitters" => "panel-page-emitters",
        "Forces" => "panel-page-forces",
        "Scene" => "panel-page-scene",
        other => return SharedString::from(other.to_owned()),
    };
    rox_i18n::t!(key)
}

/// The fold, not `is_ascii`, decides: Beyoncé and Straße fold back to Latin letters.
pub fn shows_reading(name: &str, reading: &str, show: bool) -> bool {
    show && !reading.is_empty()
        && reading != name
        && !name.is_ascii()
        && !rox_library::fold::fold(name).is_ascii()
}

pub fn named(name: &str, reading: &str, show: bool) -> impl IntoElement + use<> {
    if !shows_reading(name, reading, show) {
        return StyledText::new(SharedString::from(name.to_owned()));
    }
    let mut text = String::with_capacity(name.len() + reading.len() + 3);
    text.push_str(name);
    text.push_str(" (");
    text.push_str(reading);
    text.push(')');

    let faint = name.len()..text.len();
    StyledText::new(SharedString::from(text)).with_highlights([(
        faint,
        HighlightStyle {
            color: Some(palette::text_faint().into()),
            ..Default::default()
        },
    )])
}

pub trait PanelSettings: Panel {
    fn state(&self) -> AppState;

    fn pages(&self) -> &'static [(&'static str, &'static str)] {
        &[]
    }

    fn surface_shader(&self) -> bool {
        true
    }

    fn page_body(
        &mut self,
        page: &'static str,
        q: &Query,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> PageBody {
        let _ = (page, q, window, cx);
        PageBody::new()
    }

    fn chrome(&self) -> &PanelChrome;

    fn chrome_mut(&mut self) -> &mut PanelChrome;

    fn custom_title(&self) -> Option<&str> {
        self.chrome().title.as_deref()
    }

    /// The name the tab shows with no custom title, for a panel whose kind doesn't say it.
    fn default_title(&self) -> Option<SharedString> {
        None
    }

    /// Implementations must repaint their hosting tab panel ([`refresh_tab_panel`]).
    fn set_custom_title(&mut self, title: Option<String>, cx: &mut Context<Self>);

    fn has_own_font(&self) -> bool {
        false
    }

    fn has_slider(&self) -> bool {
        false
    }

    fn theme(&self) -> PanelTheme {
        self.chrome().theme.clone()
    }

    fn set_theme(&mut self, theme: PanelTheme, cx: &mut Context<Self>) {
        self.chrome_mut().theme = theme;
        cx.notify();
    }

    /// Read the value off `chrome().locked`, which sidesteps the dock trait's `locked`.
    fn set_locked(&mut self, on: bool, cx: &mut Context<Self>) {
        self.chrome_mut().locked = on;
        cx.notify();
    }

    fn set_anchor(&mut self, on: bool, cx: &mut Context<Self>) {
        self.chrome_mut().anchor = on;
        cx.notify();
    }

    fn composite(&self) -> bool {
        false
    }

    fn set_hide_controls(&mut self, on: bool, cx: &mut Context<Self>) {
        self.chrome_mut().hide_controls = on;
        cx.notify();
    }

    fn set_max_width(&mut self, px: Option<f32>, cx: &mut Context<Self>) {
        self.chrome_mut().max_width = px;
        cx.notify();
    }

    fn set_max_height(&mut self, px: Option<f32>, cx: &mut Context<Self>) {
        self.chrome_mut().max_height = px;
        cx.notify();
    }

    fn set_min_width(&mut self, px: Option<f32>, cx: &mut Context<Self>) {
        self.chrome_mut().min_width = px;
        cx.notify();
    }

    fn set_min_height(&mut self, px: Option<f32>, cx: &mut Context<Self>) {
        self.chrome_mut().min_height = px;
        cx.notify();
    }

    fn appearance_section(
        &mut self,
        q: &Query,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Vec<Section> {
        let _ = (q, window, cx);
        Vec::new()
    }

    fn behavior_section(
        &mut self,
        q: &Query,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Vec<Section> {
        let _ = (q, window, cx);
        Vec::new()
    }
}

const LINK_MAX: usize = 8;

const CHROME_BAR_MAX: Pixels = px(48.);

pub fn chrome_bar(bar: Div) -> Div {
    div()
        .size_full()
        .bg(palette::bg_root())
        .flex()
        .flex_col()
        .child(bar.w_full().h_full().max_h(CHROME_BAR_MAX))
}

thread_local! {
    /// How far the panel being built fades its scrolling edges and the style it picked, or
    /// None for a panel that doesn't. Set around a panel's build.
    static EDGE_FADE: std::cell::Cell<Option<(f32, Option<EdgeFadeStyle>)>> =
        const { std::cell::Cell::new(Some((palette::EDGE_FADE_SIZE, None))) };
}

/// The most of a short scrolling box one edge's fade covers, whatever length is set.
const EDGE_FADE_SHARE: f32 = 0.35;

/// Fades the ends of a scrolling box where it has more past them, growing in over the first
/// stretch scrolled. Add it after the box, the way its scrollbar is added. It paints at the
/// box's own bounds, wherever it sits itself.
///
/// A solid panel paints its color over the edge. A see-through one would lose its backdrop
/// there, so it has gpui dim the box's rows and tiles themselves. The panel's Fade Style picks
/// either one outright.
pub fn scroll_fades(handle: &ScrollHandle, axis: Axis) -> impl IntoElement + use<> {
    scroll_fades_on(handle, axis, palette::bg_root())
}

/// [`scroll_fades`] for a box on a background other than the root one.
pub fn scroll_fades_on(handle: &ScrollHandle, axis: Axis, base: Rgba) -> impl IntoElement + use<> {
    let fade = EDGE_FADE.get();
    let items = fade.is_some_and(|(_, style)| match style {
        Some(style) => style == EdgeFadeStyle::Items,
        None => !palette::surfaces_opaque(),
    });

    // Items is set on the handle and done by gpui as the box paints. Overlay is the canvas.
    handle.set_edge_fade(fade.filter(|_| items).map(|(size, _)| gpui::EdgeFade {
        axis,
        size: px(size),
        share: EDGE_FADE_SHARE,
    }));
    let size = fade.filter(|_| !items).map(|(size, _)| size);
    let handle = handle.clone();

    canvas(
        |_, _, _| {},
        move |_, _, window, _| {
            let max = handle.max_offset().along(axis);
            let Some(size) = size.filter(|_| max > px(0.5)) else {
                return;
            };

            let bounds = handle.bounds();
            let length = bounds.size.along(axis);
            let reach = (length * EDGE_FADE_SHARE).min(px(size));
            if reach <= px(1.) {
                return;
            }

            let scrolled = (-handle.offset().along(axis)).clamp(px(0.), max);
            for (past, leading) in [(scrolled, true), (max - scrolled, false)] {
                let strength = (past / reach).clamp(0., 1.);
                if strength < 0.02 {
                    continue;
                }

                let mut edge = bounds;
                edge.size = edge.size.apply_along(axis, |_| reach);
                if !leading {
                    edge.origin = edge.origin.apply_along(axis, |at| at + length - reach);
                }

                // At full strength on a see-through panel too, or the rows would only dim.
                let solid = palette::alpha(base, (strength * 255.).round() as u8);
                let clear = palette::alpha(base, 0);
                // gpui runs 0 degrees from the bottom up and 90 from the left across.
                let angle = match (axis, leading) {
                    (Axis::Vertical, true) => 180.,
                    (Axis::Vertical, false) => 0.,
                    (Axis::Horizontal, true) => 90.,
                    (Axis::Horizontal, false) => 270.,
                };
                window.paint_quad(gpui::fill(
                    edge,
                    linear_gradient(
                        angle,
                        linear_color_stop(solid, 0.0),
                        linear_color_stop(clear, 1.0),
                    ),
                ));
            }
        },
    )
    .absolute()
    .size_full()
}

/// [`scroll_fades`] for a list of rows.
pub fn list_fades(handle: &UniformListScrollHandle) -> impl IntoElement + use<> {
    scroll_fades(&handle.0.borrow().base_handle, Axis::Vertical)
}

/// Building under the scope covers eager style reads; the wrapper re-enters it for layout, prepaint
/// and paint. The radius sits on the body's quad: gpui content masks are rectangular.
pub fn themed(chrome: &PanelChrome, build: impl FnOnce() -> Div) -> AnyElement {
    themed_root(chrome, rox_panel_kit::arm_window_move, build)
}

/// How tall [`themed`] draws a panel whose content is `inner` tall. `inner` is measured at the
/// panel's own text size.
pub fn framed_height(chrome: &PanelChrome, inner: impl FnOnce() -> Pixels) -> Pixels {
    let theme = &chrome.theme;
    let app = rox_core::settings::app_frame();

    let around = [
        theme.margin.unwrap_or(app.margin),
        theme.padding.unwrap_or(app.padding),
        theme.border_sides(app.border),
    ]
    .into_iter()
    .map(|sides| sides.positive())
    .fold(0., |height, sides| height + sides.top + sides.bottom);

    panel_env(None, own_text_scale(theme), inner) + px(around)
}

/// [`themed`] for a panel that is mostly bare bar: anchored, a double-click on it zooms the window.
pub fn themed_bar(chrome: &PanelChrome, build: impl FnOnce() -> Div) -> AnyElement {
    let anchored = |root| rox_panel_kit::zoom_on_second_press(rox_panel_kit::arm_window_move(root));
    themed_root(chrome, anchored, build)
}

fn themed_root(
    chrome: &PanelChrome,
    anchored: impl FnOnce(Div) -> Div,
    build: impl FnOnce() -> Div,
) -> AnyElement {
    let theme = &chrome.theme;
    let scope = theme.scope();
    let scoped = scope.is_some();
    let anchor = chrome.anchor;
    let probe = chrome.send.clone();

    let app = rox_core::settings::app_frame();
    // Through `positive`: layout dumps aren't sanitized, and a negative inset escapes the cell.
    let margin = theme.margin.unwrap_or(app.margin).positive();
    let frame = {
        let padding = theme.padding.unwrap_or(app.padding).positive();
        let rounding = theme.rounding.unwrap_or(app.rounding);

        let border = theme.border_sides(app.border).positive();
        let font = theme.font.clone();
        let case = theme.letter_case;
        let fades = theme
            .fades_edges()
            .then(|| (theme.edge_fade_size(), theme.edge_fade_style));
        let shadow = palette::PanelTheme {
            text_shadow: theme.text_shadow,
            shadow_strength: theme.shadow_strength,
            shadow_color: theme.shadow_color.clone(),
            ..Default::default()
        };
        move || {
            // Always set, even off: the shadow cascades, and a panel nested in a shadowed one
            // keeps its own setting.
            let outer = EDGE_FADE.replace(fades);
            let built = build();
            EDGE_FADE.set(outer);

            let mut body = built.text_shadow(shadow.text_shadow());
            // The window root's text color is set outside the scope, so text that inherits it
            // would miss the panel's own.
            if scoped {
                let text = body.text_style().get_or_insert_default();
                text.color.get_or_insert(palette::text_bright().into());
            }
            if let Some(font) = font {
                body = body.font_family(font);
            }
            // Like the font, left unset to cascade, so a group's case reaches its children.
            if let Some(case) = case {
                body = body.text_case(case.text_case());
            }
            if padding.any() {
                body = body
                    .pt(px(padding.top))
                    .pr(px(padding.right))
                    .pb(px(padding.bottom))
                    .pl(px(padding.left));
            }
            if rounding > 0.0 {
                body = body.rounded(px(rounding));
            }
            if border.any() {
                let widths = &mut body.style().border_widths;
                for (side, width) in [
                    (&mut widths.top, border.top),
                    (&mut widths.right, border.right),
                    (&mut widths.bottom, border.bottom),
                    (&mut widths.left, border.left),
                ] {
                    if width > 0.0 {
                        *side = Some(AbsoluteLength::from(px(width)));
                    }
                }
                body = body.border_color(palette::border());
            }
            let mut root = if margin.any() {
                div()
                    .size_full()
                    .pt(px(margin.top))
                    .pr(px(margin.right))
                    .pb(px(margin.bottom))
                    .pl(px(margin.left))
                    .child(body)
            } else {
                body
            };
            if anchor {
                root = anchored(root);
            }
            if let Some(key) = probe {
                root = root.relative().child(crate::share::size_probe(&key));
            }
            root.into_any_element()
        }
    };

    let rem_scale = own_text_scale(theme);

    let surface = shader::PanelSurface::build(chrome, margin);
    if scope.is_none() && rem_scale.is_none() && surface.is_none() && !rox_dock::picking() {
        return frame();
    }

    let child = panel_env(scope.as_ref(), rem_scale, frame);
    Themed {
        scope,
        rem_scale,
        surface,
        child,
    }
    .into_any_element()
}

pub fn own_text_scale(theme: &palette::PanelTheme) -> Option<f32> {
    theme
        .font_scale
        .map(|s| s.clamp(palette::PANEL_FONT_SCALE_MIN, palette::PANEL_FONT_SCALE_MAX))
        .filter(|s| (s - 1.0).abs() > 0.001)
}

fn panel_env<R>(
    scope: Option<&palette::Scope>,
    rem_scale: Option<f32>,
    f: impl FnOnce() -> R,
) -> R {
    let scaled = move || match rem_scale {
        Some(s) => palette::rem_scaled(s, f),
        None => f(),
    };
    match scope {
        Some(scope) => palette::scoped(scope, scaled),
        None => scaled(),
    }
}

struct Themed {
    scope: Option<palette::Scope>,
    rem_scale: Option<f32>,
    surface: Option<shader::PanelSurface>,
    child: AnyElement,
}

impl Element for Themed {
    type RequestLayoutState = ();
    type PrepaintState = ();

    fn id(&self) -> Option<gpui::ElementId> {
        None
    }

    fn source_location(&self) -> Option<&'static core::panic::Location<'static>> {
        None
    }

    fn request_layout(
        &mut self,
        _id: Option<&GlobalElementId>,
        _inspector_id: Option<&InspectorElementId>,
        window: &mut Window,
        cx: &mut App,
    ) -> (LayoutId, ()) {
        // `with_rem_size` is paint-only, so override the base the way the window root does.
        let base = window.rem_size();
        if let Some(scale) = self.rem_scale {
            window.set_rem_size(base * scale);
        }
        let layout_id = panel_env(self.scope.as_ref(), self.rem_scale, || {
            self.child.request_layout(window, cx)
        });
        if self.rem_scale.is_some() {
            window.set_rem_size(base);
        }
        (layout_id, ())
    }

    fn prepaint(
        &mut self,
        _id: Option<&GlobalElementId>,
        _inspector_id: Option<&InspectorElementId>,
        bounds: Bounds<Pixels>,
        _request_layout: &mut Self::RequestLayoutState,
        window: &mut Window,
        cx: &mut App,
    ) {
        crate::picker::probe(bounds, window, cx);

        let scope = self.scope.as_ref();
        let rem_scale = self.rem_scale;
        let child = &mut self.child;

        let rem = rem_scale.map(|scale| window.rem_size() * scale);
        window.with_rem_size(rem, |window| {
            panel_env(scope, rem_scale, || {
                child.prepaint(window, cx);
            });
        });
    }

    fn paint(
        &mut self,
        _id: Option<&GlobalElementId>,
        _inspector_id: Option<&InspectorElementId>,
        bounds: Bounds<Pixels>,
        _request_layout: &mut Self::RequestLayoutState,
        _prepaint: &mut Self::PrepaintState,
        window: &mut Window,
        cx: &mut App,
    ) {
        let scope = self.scope.as_ref();
        let rem_scale = self.rem_scale;
        let child = &mut self.child;
        let rem = rem_scale.map(|scale| window.rem_size() * scale);

        if self
            .surface
            .as_ref()
            .is_some_and(shader::PanelSurface::wants_mask)
        {
            let instance = window.current_view().as_u64();
            window.with_shader_mask_span(instance, |window| {
                window.with_rem_size(rem, |window| {
                    panel_env(scope, rem_scale, || child.paint(window, cx));
                });
            });
            // Post-order: the body is in the scene before the shader records, so a screen pass
            // samples it.
            if let Some(surface) = &self.surface {
                surface.paint(bounds, window, cx);
            }
            return;
        }

        let mut body = |window: &mut Window, cx: &mut App| {
            window.with_rem_size(rem, |window| {
                panel_env(scope, rem_scale, || child.paint(window, cx));
            });
        };
        match self.surface.take() {
            Some(surface) => shader::paint_with_surface(surface, bounds, window, cx, body),
            None => body(window, cx),
        }
    }
}

impl IntoElement for Themed {
    type Element = Self;

    fn into_element(self) -> Self::Element {
        self
    }
}

const STRIP_SEEK: f64 = 15.0;

/// The caller must keep the view awake with `cx.observe(&player, ...)`, or play/pause goes stale.
pub fn transport_strip<P: 'static>(
    player: &Entity<Player>,
    library: &Entity<Library>,
    cx: &mut Context<P>,
) -> Div {
    let random = {
        let player = player.clone();
        let library = library.clone();
        rox_panel_kit::ui::icon_button(icons::DICE, false, move |_, _, cx| {
            player.update(cx, |player, cx| player.play_random(&library, cx));
        })
    };
    transport_nudges(player, cx).child(random)
}

pub fn transport_nudges<P: 'static>(player: &Entity<Player>, cx: &mut Context<P>) -> Div {
    let playing = player.read(cx).is_playing();
    let button = |icon: &'static str,
                  player: Entity<Player>,
                  verb: fn(&mut Player, &mut Context<Player>)| {
        rox_panel_kit::ui::icon_button(icon, false, move |_, _, cx| player.update(cx, verb))
    };
    div()
        .flex()
        .flex_row()
        .items_center()
        .gap(tokens::SPACE_SM)
        .child(button(icons::SEEK_BACK, player.clone(), |p, _| {
            p.seek_by(-STRIP_SEEK)
        }))
        .child(button(
            if playing { icons::PAUSE } else { icons::PLAY },
            player.clone(),
            |p, _| p.toggle_pause(),
        ))
        .child(button(icons::SEEK_FORWARD, player.clone(), |p, _| {
            p.seek_by(STRIP_SEEK)
        }))
}

struct PopoutHost {
    panel_view: Arc<dyn PanelView>,
    state: AppState,
    backdrop: WindowBackdrop,
    context_menu: Option<(Point<Pixels>, Entity<PopupMenu>, Subscription)>,
    focus: FocusHandle,
    window_id: u64,
    _backdrop_changed: Subscription,
}

impl Drop for PopoutHost {
    fn drop(&mut self) {
        PANEL_WINDOWS.write().unwrap().remove(&self.window_id);
    }
}

impl PopoutHost {
    fn open_menu(&mut self, position: Point<Pixels>, window: &mut Window, cx: &mut Context<Self>) {
        let panel = self.panel_view.clone();
        let menu = PopupMenu::build(window, cx, move |menu, window, cx| {
            panel.dropdown_menu(menu, window, cx)
        });
        menu.focus_handle(cx).focus(window);
        let subscription = cx.subscribe(&menu, |this, _, _: &DismissEvent, cx| {
            this.context_menu = None;
            cx.notify();
        });
        self.context_menu = Some((position, menu, subscription));
        cx.notify();
    }
}

impl Render for PopoutHost {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let player = self.state.player.entity_id();
        palette::note_focus(player, window.is_window_active(), cx);
        rox_dock::note_shown(&self.panel_view, cx);

        window_body(player, || {
            let body = div()
                .flex()
                .flex_col()
                .size_full()
                .track_focus(&self.focus)
                .key_context("Workspace")
                .on_action(cx.listener(|this, _: &TogglePlayback, _, cx| {
                    this.state
                        .player
                        .update(cx, |player, _| player.toggle_pause());
                }))
                .on_action(cx.listener(|this, _: &SeekBackward, _, cx| {
                    this.state
                        .player
                        .update(cx, |player, _| player.seek_by(-5.0));
                }))
                .on_action(cx.listener(|this, _: &SeekForward, _, cx| {
                    this.state
                        .player
                        .update(cx, |player, _| player.seek_by(5.0));
                }))
                .on_action(cx.listener(|this, _: &OpenPanelSettings, window, cx| {
                    this.panel_view.open_settings(window, cx);
                }))
                // The app-wide handler would raise the main window's search, away from this one.
                .on_action(|_: &FocusSearch, _, _| {})
                .bg(palette::bg_elevated())
                .text_color(palette::text_bright())
                .text_sm()
                .on_mouse_down(MouseButton::Right, {
                    let host = cx.entity().downgrade();
                    move |event: &MouseDownEvent, window, cx| {
                        let (host, position) = (host.clone(), event.position);
                        gpui_component::menu::offer_menu(window, cx, move |window, cx| {
                            host.update(cx, |host, cx| host.open_menu(position, window, cx))
                                .is_ok()
                        });
                    }
                })
                .children(self.backdrop.layer(&self.state.now_art, window, cx))
                .child(self.panel_view.view())
                .children(crate::floating::layer(window, cx))
                .when_some(self.context_menu.as_ref(), |this, (position, menu, _)| {
                    this.child(
                        deferred(
                            anchored().child(
                                div()
                                    .w(window.bounds().size.width)
                                    .h(window.bounds().size.height)
                                    .occlude()
                                    .child(
                                        anchored()
                                            .position(*position)
                                            .snap_to_window_with_margin(px(8.))
                                            .child(menu.clone()),
                                    ),
                            ),
                        )
                        .with_priority(1),
                    )
                })
                .into_any_element();

            crate::picker::over(body, window, cx)
        })
    }
}

#[cfg(test)]
mod chrome_tests {
    use super::*;

    #[derive(Default, Serialize, Deserialize)]
    struct StubConfig {
        #[serde(default)]
        tile: f32,
        #[serde(flatten)]
        chrome: PanelChrome,
    }

    #[test]
    fn chrome_round_trips_with_a_shader() {
        let mut chrome = PanelChrome {
            title: Some("Wall".to_string()),
            locked: true,
            ..PanelChrome::default()
        };
        chrome.shader = Some(PanelShader {
            enabled: true,
            source: "fn fs_user(uv: vec2<f32>) -> vec4<f32> { return vec4<f32>(1.0); }".to_string(),
            name: None,
            path: Some("/tmp/smudge.wgsl".into()),
            routes: vec![rox_viz::signal::Route {
                enabled: true,
                signal: 3,
                target: shader::slot_target(1),
                from: 0.0,
                to: 1.0,
                ..rox_viz::signal::Route::default()
            }],
            manual: vec![(4, 0.25)],
            run_when_idle: true,
        });
        let config = StubConfig { tile: 96.0, chrome };

        let dumped = serde_json::to_value(&config).expect("dump");
        let read: StubConfig = serde_json::from_value(dumped).expect("read back");

        assert_eq!(read.tile, 96.0);
        assert_eq!(read.chrome.title.as_deref(), Some("Wall"));
        let shader = read
            .chrome
            .shader
            .expect("the shader survives the round trip");
        assert!(shader.enabled);
        assert!(shader.run_when_idle);
        assert!(shader.source.contains("fs_user"));
        assert_eq!(shader.routes.len(), 1);
        assert_eq!(shader.routes[0].target, "slot1");
        assert_eq!(shader::manual_value(&shader.manual, 4), Some(0.25));
    }

    #[test]
    fn chrome_without_a_shader_writes_no_field() {
        let config = StubConfig::default();
        let dumped = serde_json::to_value(&config).expect("dump");
        assert!(
            dumped.get("shader").is_none(),
            "an unshaded panel shouldn't grow a shader key: {dumped}"
        );
    }

    #[test]
    fn an_old_dump_loads_clean() {
        let dumped = serde_json::json!({
            "tile": 120.0,
            "title": "Grid",
            "locked": true,
            "max_width": 400.0,
        });
        let read: StubConfig = serde_json::from_value(dumped).expect("old dumps still load");
        assert_eq!(read.tile, 120.0);
        assert_eq!(read.chrome.title.as_deref(), Some("Grid"));
        assert!(read.chrome.locked);
        assert_eq!(read.chrome.max_width, Some(400.0));
        assert!(read.chrome.shader.is_none());
    }

    #[test]
    fn a_min_over_the_max_raises_the_cap() {
        let floor = gpui::size(px(120.), px(80.));
        let chrome = PanelChrome {
            min_width: Some(500.),
            max_width: Some(300.),
            min_height: Some(400.),
            max_height: Some(200.),
            ..PanelChrome::default()
        };
        let min = chrome_min_size(&chrome, floor);
        let max = chrome_max_size(&chrome, floor);
        assert_eq!(min.width, px(500.));
        assert_eq!(min.height, px(400.));
        assert_eq!(max.width, px(500.));
        assert_eq!(max.height, px(400.));

        let sane = PanelChrome {
            min_width: Some(200.),
            max_width: Some(600.),
            min_height: Some(300.),
            ..PanelChrome::default()
        };
        assert_eq!(chrome_max_size(&sane, floor).width, px(600.));
        assert_eq!(chrome_max_size(&sane, floor).height, Pixels::MAX);
    }

    #[test]
    fn an_explicit_min_goes_under_the_floor() {
        let floor = gpui::size(px(120.), px(80.));
        let compact = PanelChrome {
            min_width: Some(40.),
            max_width: Some(60.),
            min_height: Some(12.),
            ..PanelChrome::default()
        };
        assert_eq!(chrome_min_size(&compact, floor).width, px(40.));
        assert_eq!(chrome_min_size(&compact, floor).height, px(12.));
        assert_eq!(chrome_max_size(&compact, floor).width, px(60.));

        assert_eq!(
            chrome_min_size(&PanelChrome::default(), floor),
            gpui::size(px(120.), px(80.))
        );

        let negative = PanelChrome {
            min_height: Some(-20.),
            ..PanelChrome::default()
        };
        assert_eq!(chrome_min_size(&negative, floor).height, px(0.));
    }
}

#[cfg(test)]
mod naming_tests {
    use super::shows_reading;

    #[test]
    fn a_latin_name_never_takes_a_reading() {
        assert!(!shows_reading("USAO", "USAO", true));
        assert!(!shows_reading("Beyoncé", "Beyonce", true));
        assert!(!shows_reading("Straße", "Strasse", true));
        assert!(!shows_reading("Sigur Rós", "Sigur Ros", true));
    }

    #[test]
    fn a_non_latin_name_takes_its_reading() {
        assert!(shows_reading("秋ノ風", "Aki no kaze", true));
        assert!(shows_reading("米津玄師", "Yonezu Kenshi", true));
        assert!(shows_reading("Мельница", "Melnitsa", true));
    }

    #[test]
    fn a_reading_that_adds_nothing_is_dropped() {
        assert!(!shows_reading("秋ノ風", "秋ノ風", true));
        assert!(!shows_reading("秋ノ風", "", true));
    }

    #[test]
    fn the_switch_turns_every_reading_off() {
        assert!(!shows_reading("秋ノ風", "Aki no kaze", false));
        assert!(!shows_reading("米津玄師", "Yonezu Kenshi", false));
    }
}

#[cfg(test)]
mod tests {
    use super::{
        CopyText, Lines, PanelChrome, PillSide, artist_and_album, artist_and_title, copy_lines,
        pill_side, themed,
    };
    use gpui::{
        Bounds, Context, Div, Hsla, IntoElement, ParentElement as _, Render, Styled as _,
        TestAppContext, Window, div, point, px, size,
    };
    use rox_design::palette;
    use std::cell::RefCell;
    use std::collections::HashMap;
    use std::path::PathBuf;
    use std::rc::Rc;

    #[test]
    fn artist_and_album_copy_as_one_line_and_a_lone_half_stands_alone() {
        let text = |artist: &str, album: &str| CopyText {
            path: PathBuf::new(),
            title: "Teardrop".into(),
            artist: artist.into(),
            album: album.into(),
        };

        assert_eq!(
            artist_and_album(&text("Massive Attack", "Mezzanine")),
            "Massive Attack - Mezzanine"
        );
        assert_eq!(artist_and_album(&text("", "Mezzanine")), "Mezzanine");
        assert_eq!(
            artist_and_album(&text("Massive Attack", "")),
            "Massive Attack"
        );
        assert_eq!(artist_and_album(&text("", "")), "");

        // Three rows of one album and one of another, as a selection across both gives.
        let rows = [
            text("Massive Attack", "Mezzanine"),
            text("Massive Attack", "Mezzanine"),
            text("Portishead", "Dummy"),
            text("Massive Attack", "Mezzanine"),
        ];
        assert_eq!(
            copy_lines(artist_and_album, Lines::Once, &rows),
            ["Massive Attack - Mezzanine", "Portishead - Dummy"]
        );
        assert_eq!(
            copy_lines(|t| t.album.clone(), Lines::PerRow, &rows),
            ["Mezzanine", "Mezzanine", "Dummy", "Mezzanine"]
        );
    }

    #[test]
    fn artist_and_title_copy_as_one_line_for_every_row() {
        let text = |artist: &str, title: &str| CopyText {
            path: PathBuf::new(),
            title: title.into(),
            artist: artist.into(),
            album: "Mezzanine".into(),
        };

        let rows = [
            text("Massive Attack", "Teardrop"),
            text("Massive Attack", "Angel"),
            text("", "Teardrop"),
        ];
        assert_eq!(
            copy_lines(artist_and_title, Lines::PerRow, &rows),
            [
                "Massive Attack - Teardrop",
                "Massive Attack - Angel",
                "Teardrop"
            ]
        );
    }

    fn strip(top: f32, height: f32) -> Option<Bounds<gpui::Pixels>> {
        Some(Bounds::new(
            point(px(40.), px(top)),
            size(px(600.), px(height)),
        ))
    }

    #[test]
    fn a_short_strip_keeps_its_pill_off_the_pointer() {
        assert_eq!(pill_side(strip(700., 24.), 1.0), PillSide::Above);

        assert_eq!(pill_side(strip(4., 24.), 1.0), PillSide::Below);

        assert_eq!(pill_side(strip(700., 120.), 1.0), PillSide::Inside);
        assert_eq!(pill_side(None, 1.0), PillSide::Inside);
    }

    #[test]
    fn the_pill_placement_follows_the_font_scale() {
        assert_eq!(pill_side(strip(700., 60.), 1.0), PillSide::Inside);
        assert_eq!(pill_side(strip(700., 60.), 2.0), PillSide::Above);

        assert_eq!(pill_side(strip(40., 24.), 1.0), PillSide::Above);
        assert_eq!(pill_side(strip(40., 24.), 2.0), PillSide::Below);
    }

    #[test]
    fn only_the_inspected_canvas_covers_its_own_panels() {
        use super::{cover_with_inspector, uncover_inspector, under_inspector};
        use gpui::EntityId;

        let (one, two) = (EntityId::from(1u64), EntityId::from(2u64));
        let (milkdrop, lyrics, docked) = (
            EntityId::from(10u64),
            EntityId::from(11u64),
            EntityId::from(12u64),
        );

        let mut changed = cover_with_inspector(one, vec![milkdrop, lyrics]);
        changed.sort();
        assert_eq!(changed, [milkdrop, lyrics]);
        assert!(under_inspector(milkdrop));
        assert!(!under_inspector(docked));

        // The inspector moving to another canvas hands the cover over in one step.
        assert_eq!(
            cover_with_inspector(two, vec![lyrics, docked]),
            [milkdrop, docked]
        );
        assert!(!under_inspector(milkdrop));

        assert!(uncover_inspector(one).is_empty());
        assert!(under_inspector(docked));

        let mut changed = uncover_inspector(two);
        changed.sort();
        assert_eq!(changed, [lyrics, docked]);
        assert!(!under_inspector(lyrics));
    }

    type Seen = Rc<RefCell<HashMap<&'static str, Hsla>>>;

    /// Draws nothing and notes the text color it would have inherited.
    fn probe(name: &'static str, seen: &Seen) -> impl IntoElement + use<> {
        let seen = seen.clone();
        gpui::canvas(
            |_, _, _| (),
            move |_, _, window, _| {
                seen.borrow_mut().insert(name, window.text_style().color);
            },
        )
        .size(px(10.))
    }

    fn panel(colors: &[(&str, u32)], body: impl FnOnce() -> Div) -> gpui::AnyElement {
        let mut chrome = PanelChrome::default();
        for (role, color) in colors {
            chrome.theme.set_color(role, Some(gpui::rgb(*color)));
        }
        themed(&chrome, body)
    }

    struct Inherits {
        seen: Seen,
    }

    impl Render for Inherits {
        fn render(&mut self, _window: &mut Window, _cx: &mut Context<Self>) -> impl IntoElement {
            let seen = &self.seen;
            let own = ("text_bright", 0x112233);

            // The window's own color is one no role holds, so an inherited one can't be mistaken.
            div()
                .size_full()
                .text_color(gpui::rgb(0xabcdef))
                .child(panel(&[], || div().child(probe("plain", seen))))
                .child(panel(&[own], || {
                    div().child(probe("title", seen)).child(
                        div()
                            .text_color(gpui::rgb(0x445566))
                            .child(probe("playing", seen)),
                    )
                }))
                .child(panel(&[own], || {
                    div()
                        .text_color(gpui::rgb(0x778899))
                        .child(probe("body", seen))
                }))
                .child(panel(&[own], || {
                    div()
                        .child(panel(&[], || div().child(probe("nested", seen))))
                        .child(panel(&[("accent", 0x665544)], || {
                            div().child(probe("nested own", seen))
                        }))
                }))
        }
    }

    #[gpui::test]
    fn text_with_no_color_of_its_own_takes_the_panels(cx: &mut TestAppContext) {
        let seen = Seen::default();
        let (_, cx) = cx.add_window_view(|_, _| Inherits { seen: seen.clone() });
        cx.run_until_parked();

        let seen = seen.borrow();
        let hex = |color: u32| Hsla::from(gpui::rgb(color));
        assert_eq!(seen["plain"], hex(0xabcdef), "no overrides, no color set");
        assert_eq!(seen["title"], hex(0x112233));
        assert_eq!(seen["playing"], hex(0x445566), "a nearer color wins");
        assert_eq!(seen["body"], hex(0x778899), "so does the body's own");
        assert_eq!(seen["nested"], hex(0x112233), "a group's color cascades");
        assert_eq!(
            seen["nested own"],
            Hsla::from(palette::text_bright()),
            "a panel with colors of its own starts from the app's, as its palette does"
        );
    }
}
