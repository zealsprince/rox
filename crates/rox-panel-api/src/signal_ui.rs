pub mod routes;
pub mod slots;

use std::collections::{HashMap, HashSet};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use gpui::{
    AnyElement, BorderStyle, Bounds, Context, Div, Entity, Focusable as _, Global, MouseButton,
    MouseDownEvent, Pixels, Rgba, SharedString, Subscription, Window, canvas, div, point,
    prelude::*, px, size, svg,
};
use gpui_component::button::Button;
use gpui_component::input::{Input, InputEvent, InputState};
use gpui_component::menu::{ContextMenuExt, DropdownMenu as _, PopupMenuItem};
use gpui_component::tooltip::Tooltip;
use gpui_component::{Disableable as _, Icon, Sizable as _};

use rox_viz::signal::{
    AGGREGATE_RATE_MAX, Curve, PERIOD_MAX, PERIOD_MIN, POWER_MAX, POWER_MIN, Route, Shape, Signal,
    SignalHub, Source, Wave,
};

use crate::panel::{self, ScrubState, ValueEdit, toggle};
use rox_design::assets::icons;
use rox_design::{palette, tokens};
use rox_panel_kit::PlaceholderKey as _;
use rox_panel_kit::ui::{self as settings_ui, SECTION_GAP};

const SLIDER_MIN_HZ: f32 = 20.0;
const SLIDER_MAX_HZ: f32 = 20_000.0;
const MIN_RATIO: f32 = 1.2;

const SPAN_OVER: f32 = 4.0;

pub trait RouteTargets {
    fn targets(&self) -> Vec<(String, String)>;

    /// Unknown ids must do nothing, so a stale config goes quiet rather than misfiring.
    fn apply(&mut self, id: &str, value: f32);
}

pub fn apply_routes(routes: &[Route], hub: &SignalHub, targets: &mut impl RouteTargets) {
    for route in routes {
        if !route.enabled || route.time.is_some() {
            continue;
        }
        let Some(signal) = hub.value(route.signal) else {
            continue;
        };
        targets.apply(&route.target, span(route, signal));
    }
}

pub fn apply_time_routes(routes: &[Route], seconds: f64, targets: &mut impl RouteTargets) {
    for route in routes {
        let Some(wave) = route.time.filter(|_| route.enabled) else {
            continue;
        };
        targets.apply(&route.target, span(route, wave.at(seconds)));
    }
}

pub fn span(route: &Route, reading: f32) -> f32 {
    let x = route.curve.bend(reading);
    route.from + (route.to - route.from) * x
}

pub fn timed(routes: &[Route]) -> bool {
    routes
        .iter()
        .any(|route| route.enabled && route.time.is_some())
}

pub trait SignalHost: 'static + Sized {
    fn hub(&self) -> &Arc<SignalHub>;
    fn signal_ui(&self) -> &SignalUi;
    fn signal_ui_mut(&mut self) -> &mut SignalUi;
    fn value_edit(&self) -> &ValueEdit;

    fn routes(&self) -> &[Route] {
        &[]
    }
}

pub trait RouteHost: SignalHost {
    fn routes_mut(&mut self) -> &mut Vec<Route>;

    fn span_lines(&self, _target: &str) -> Option<(SharedString, SharedString)> {
        None
    }

    fn has_clock(&self) -> bool {
        false
    }

    fn signed(&self, _target: &str) -> bool {
        false
    }
}

pub(crate) struct RowStates<T> {
    seen: Vec<Route>,
    rows: Vec<T>,
}

impl<T> Default for RowStates<T> {
    fn default() -> Self {
        RowStates {
            seen: Vec::new(),
            rows: Vec::new(),
        }
    }
}

impl<T: Default> RowStates<T> {
    pub(crate) fn sync(&mut self, routes: &[Route]) {
        if self.seen == routes {
            return;
        }

        if self.seen.len() == routes.len() {
            self.rows.resize_with(routes.len(), T::default);
        } else {
            let kept = matched(&self.seen, routes);
            let mut old: Vec<Option<T>> = std::mem::take(&mut self.rows)
                .into_iter()
                .map(Some)
                .collect();
            self.rows = kept
                .into_iter()
                .map(|from| from.and_then(|ix| old[ix].take()).unwrap_or_default())
                .collect();
        }

        self.seen = routes.to_vec();
    }

    pub(crate) fn is_synced(&self, routes: &[Route]) -> bool {
        self.seen == routes
    }

    pub(crate) fn get(&self, index: usize) -> Option<&T> {
        self.rows.get(index)
    }

    pub(crate) fn get_mut(&mut self, index: usize) -> Option<&mut T> {
        self.rows.get_mut(index)
    }

    pub(crate) fn iter_mut(&mut self) -> impl Iterator<Item = &mut T> {
        self.rows.iter_mut()
    }
}

fn matched(old: &[Route], new: &[Route]) -> Vec<Option<usize>> {
    let (n, m) = (old.len(), new.len());
    let mut longest = vec![vec![0usize; m + 1]; n + 1];
    for i in (0..n).rev() {
        for j in (0..m).rev() {
            longest[i][j] = match old[i] == new[j] {
                true => longest[i + 1][j + 1] + 1,
                false => longest[i + 1][j].max(longest[i][j + 1]),
            };
        }
    }

    let mut out = vec![None; m];
    let (mut i, mut j) = (0, 0);
    while i < n && j < m {
        if old[i] == new[j] {
            out[j] = Some(i);
            i += 1;
            j += 1;
        } else if longest[i + 1][j] >= longest[i][j + 1] {
            i += 1;
        } else {
            j += 1;
        }
    }

    out
}

#[derive(Default)]
struct RouteScrubs {
    from: ScrubState,
    to: ScrubState,
    period: ScrubState,
    phase: ScrubState,
    power: ScrubState,
}

#[derive(Default)]
struct SignalScrubs {
    lo: ScrubState,
    hi: ScrubState,
    smooth: ScrubState,
    threshold: ScrubState,
    rate: ScrubState,
}

#[derive(Default)]
pub struct SignalUi {
    route_scrubs: RowStates<RouteScrubs>,
    signal_scrubs: HashMap<u64, SignalScrubs>,
    /// Nothing else in the settings window takes focus, so blur alone never fires.
    rename: Option<(u64, Entity<InputState>, Subscription)>,
    rename_bounds: Arc<Mutex<Option<Bounds<Pixels>>>>,
    open_bind: Option<String>,
    open: HashSet<u64>,
}

pub fn sync<P: SignalHost>(host: &mut P) {
    if !host.signal_ui().route_scrubs.is_synced(host.routes()) {
        let routes = host.routes().to_vec();
        host.signal_ui_mut().route_scrubs.sync(&routes);
    }
    let pool = host.hub().pool();
    let ui = host.signal_ui_mut();
    ui.signal_scrubs
        .retain(|id, _| pool.iter().any(|s| s.id == *id));
    ui.open.retain(|id| pool.iter().any(|s| s.id == *id));
    for signal in &pool {
        ui.signal_scrubs.entry(signal.id).or_default();
    }
}

pub struct BandMark {
    pub label: String,
    pub lo: f32,
    pub hi: f32,
    pub dragging: bool,
}

pub fn open_bands<P: SignalHost>(host: &P) -> Vec<BandMark> {
    let ui = host.signal_ui();
    host.hub()
        .pool()
        .iter()
        .filter(|signal| ui.open.contains(&signal.id))
        .filter_map(|signal| {
            let (lo, hi) = match signal.source {
                Source::Band { lo, hi }
                | Source::Onset { lo, hi }
                | Source::Beat { lo, hi }
                | Source::Trigger { lo, hi } => (lo, hi),
                Source::Level | Source::Aggregate { .. } | Source::Track => return None,
            };
            let scrubs = ui.signal_scrubs.get(&signal.id);
            Some(BandMark {
                label: match signal.given_name() {
                    Some(name) => name.to_owned(),
                    None => SourceKind::of(&signal.source).label().to_string(),
                },
                lo,
                hi,
                dragging: scrubs.is_some_and(|s| s.lo.is_dragging() || s.hi.is_dragging()),
            })
        })
        .collect()
}

fn frac_to_hz(fraction: f32) -> f32 {
    SLIDER_MIN_HZ * (SLIDER_MAX_HZ / SLIDER_MIN_HZ).powf(fraction.clamp(0.0, 1.0))
}

fn hz_to_frac(hz: f32) -> f32 {
    (hz / SLIDER_MIN_HZ).ln() / (SLIDER_MAX_HZ / SLIDER_MIN_HZ).ln()
}

fn fmt_hz(hz: f32) -> String {
    let (number, unit) = hz_parts(hz);
    format!("{number} {unit}")
}

fn hz_parts(hz: f32) -> (String, SharedString) {
    if hz >= 1000.0 {
        (
            rox_i18n::format::format_float(hz as f64 / 1000.0, 1),
            rox_i18n::t!("unit-khz"),
        )
    } else {
        (
            rox_i18n::format::format_float(hz as f64, 0),
            rox_i18n::t!("unit-hz"),
        )
    }
}

fn hz_range(lo: f32, hi: f32) -> String {
    let (lo_number, lo_unit) = hz_parts(lo);
    let (hi_number, hi_unit) = hz_parts(hi);
    let lo = if lo_unit == hi_unit {
        lo_number
    } else {
        format!("{lo_number} {lo_unit}")
    };

    rox_i18n::t!(
        "signal-range",
        lo = lo,
        hi = format!("{hi_number} {hi_unit}")
    )
    .to_string()
}

pub fn signal_label(signal: &Signal) -> String {
    if let Some(name) = signal.given_name() {
        return name.to_owned();
    }

    source_label(signal)
}

/// What a signal follows, as an unnamed one is called.
fn source_label(signal: &Signal) -> String {
    let label = match signal.source {
        Source::Band { lo, hi } => rox_i18n::t!("signal-label-band", range = hz_range(lo, hi)),
        Source::Onset { lo, hi } => rox_i18n::t!("signal-label-onset", range = hz_range(lo, hi)),
        Source::Beat { lo, hi } => rox_i18n::t!("signal-label-beat", range = hz_range(lo, hi)),
        Source::Trigger { lo, hi } => {
            rox_i18n::t!("signal-label-trigger", range = hz_range(lo, hi))
        }
        Source::Level => rox_i18n::t!("signal-kind-level"),
        Source::Track => rox_i18n::t!("signal-kind-track"),
        Source::Aggregate { rate, .. } => rox_i18n::t!(
            "signal-label-total",
            rate = rox_i18n::format::format_float(rate as f64, 2)
        ),
    };
    label.to_string()
}

#[derive(Clone, Copy, PartialEq)]
enum SourceKind {
    Band,
    Level,
    Onset,
    Beat,
    Trigger,
    Aggregate,
    Track,
}

impl SourceKind {
    const ALL: [SourceKind; 7] = [
        SourceKind::Band,
        SourceKind::Level,
        SourceKind::Onset,
        SourceKind::Beat,
        SourceKind::Trigger,
        SourceKind::Aggregate,
        SourceKind::Track,
    ];

    fn of(source: &Source) -> SourceKind {
        match source {
            Source::Band { .. } => SourceKind::Band,
            Source::Level => SourceKind::Level,
            Source::Onset { .. } => SourceKind::Onset,
            Source::Beat { .. } => SourceKind::Beat,
            Source::Trigger { .. } => SourceKind::Trigger,
            Source::Aggregate { .. } => SourceKind::Aggregate,
            Source::Track => SourceKind::Track,
        }
    }

    fn label(self) -> SharedString {
        match self {
            SourceKind::Band => rox_i18n::t!("signal-kind-band"),
            SourceKind::Level => rox_i18n::t!("signal-kind-level"),
            SourceKind::Onset => rox_i18n::t!("signal-kind-onset"),
            SourceKind::Beat => rox_i18n::t!("signal-kind-beat"),
            SourceKind::Trigger => rox_i18n::t!("signal-kind-trigger"),
            SourceKind::Aggregate => rox_i18n::t!("signal-kind-total"),
            SourceKind::Track => rox_i18n::t!("signal-kind-track"),
        }
    }

    fn description(self) -> SharedString {
        match self {
            SourceKind::Band => rox_i18n::t!("signal-kind-band.description"),
            SourceKind::Level => rox_i18n::t!("signal-kind-level.description"),
            SourceKind::Onset => rox_i18n::t!("signal-kind-onset.description"),
            SourceKind::Beat => rox_i18n::t!("signal-kind-beat.description"),
            SourceKind::Trigger => rox_i18n::t!("signal-kind-trigger.description"),
            SourceKind::Aggregate => rox_i18n::t!("signal-kind-total.description"),
            SourceKind::Track => rox_i18n::t!("signal-kind-track.description"),
        }
    }

    fn source(self, (lo, hi): (f32, f32), (of, rate): (u64, f32)) -> Source {
        match self {
            SourceKind::Band => Source::Band { lo, hi },
            SourceKind::Onset => Source::Onset { lo, hi },
            SourceKind::Beat => Source::Beat { lo, hi },
            SourceKind::Trigger => Source::Trigger { lo, hi },
            SourceKind::Level => Source::Level,
            SourceKind::Aggregate => Source::Aggregate { of, rate },
            SourceKind::Track => Source::Track,
        }
    }
}

fn source_choices() -> Vec<(SharedString, SourceKind)> {
    SourceKind::ALL.map(|kind| (kind.label(), kind)).to_vec()
}

const ABOUT_W: Pixels = px(320.);

const BAND_SEED: (f32, f32) = (30.0, 120.0);

const TRIGGER_SEED: f32 = 0.5;

const AGGREGATE_RATE: f32 = 1.0;

/// Only the file write waits: a settings write reserializes every shard, and per scrub tick it
/// stutters the app.
pub fn persist_pool_soon(hub: &Arc<SignalHub>, cx: &mut gpui::App) {
    pool_changed(cx);

    static GEN: AtomicU64 = AtomicU64::new(0);
    let mine = GEN.fetch_add(1, Ordering::Relaxed) + 1;
    let hub = hub.clone();
    cx.spawn(async move |cx| {
        cx.background_executor()
            .timer(Duration::from_millis(200))
            .await;
        if GEN.load(Ordering::Relaxed) != mine {
            return;
        }
        let pool = hub.pool();
        rox_core::settings::Settings::update(move |s| s.look.bundle.signals = pool);
    })
    .detach();
}

#[derive(Default)]
pub struct PoolChanged;

impl Global for PoolChanged {}

pub fn pool_changed(cx: &mut gpui::App) {
    let _ = cx.default_global::<PoolChanged>();
}

pub fn observe_pool<V: 'static>(cx: &mut Context<V>) -> Subscription {
    cx.observe_global::<PoolChanged>(|_, cx| cx.notify())
}

fn edit_signal(hub: &Arc<SignalHub>, id: u64, edit: impl FnOnce(&mut Signal), cx: &mut gpui::App) {
    hub.edit(|pool| {
        if let Some(signal) = pool.iter_mut().find(|s| s.id == id) {
            edit(signal);
        }
    });
    persist_pool_soon(hub, cx);
}

/// Never request frames here: it would spin every host window at monitor refresh.
pub fn meter(hub: Arc<SignalHub>, id: u64, fill: Rgba, marker: Option<f32>) -> Div {
    div().h(px(6.)).w_full().child(
        canvas(
            move |_, _, _| {},
            move |bounds, _, window, _| {
                let value = hub.raw_value(id).unwrap_or(0.0).clamp(0.0, 1.0);

                let open = if value > 1e-4 {
                    (hub.value(id).unwrap_or(0.0) / value).clamp(0.0, 1.0)
                } else {
                    1.0
                };
                let radius = bounds.size.height / 2.0;
                window.paint_quad(gpui::quad(
                    bounds,
                    radius,
                    palette::bg_control(),
                    0.,
                    gpui::transparent_black(),
                    BorderStyle::default(),
                ));
                if value > 0.0 {
                    window.paint_quad(gpui::quad(
                        Bounds::new(
                            bounds.origin,
                            size(bounds.size.width * value, bounds.size.height),
                        ),
                        radius,
                        palette::alpha(fill, (70.0 + 140.0 * open) as u8),
                        0.,
                        gpui::transparent_black(),
                        BorderStyle::default(),
                    ));
                }
                if let Some(marker) = marker {
                    window.paint_quad(gpui::quad(
                        Bounds::new(
                            point(
                                bounds.origin.x + bounds.size.width * marker - px(0.75),
                                bounds.origin.y,
                            ),
                            size(px(1.5), bounds.size.height),
                        ),
                        0.,
                        palette::text_faint(),
                        0.,
                        gpui::transparent_black(),
                        BorderStyle::default(),
                    ));
                }
            },
        )
        .size_full(),
    )
}

pub fn scope_chip<P: 'static>(
    label: String,
    picked: bool,
    on_pick: impl Fn(&mut P, &mut Context<P>) + 'static,
    cx: &mut Context<P>,
) -> Div {
    div()
        .px(tokens::SPACE_SM)
        .py(tokens::SPACE_XS)
        .rounded(tokens::RADIUS)
        .bg(if picked {
            palette::accent()
        } else {
            palette::bg_control()
        })
        .when(!picked, |d| d.hover(|d| d.bg(palette::bg_control_hover())))
        .text_color(if picked {
            palette::text_on_accent()
        } else {
            palette::text()
        })
        .cursor_pointer()
        .on_mouse_down(
            MouseButton::Left,
            cx.listener(move |this, _, _, cx| on_pick(this, cx)),
        )
        .child(label)
}

fn attach_signal<P: RouteHost>(host: &mut P, target: String, signal: u64, cx: &mut Context<P>) {
    let known = host
        .routes()
        .iter()
        .any(|r| r.target == target && r.time.is_none() && r.signal == signal);
    if !known {
        host.routes_mut().push(Route {
            signal,
            target: target.clone(),
            ..Route::default()
        });
    }
    host.signal_ui_mut().open_bind = Some(target);
    cx.notify();
}

fn attach_time<P: RouteHost>(host: &mut P, target: String, cx: &mut Context<P>) {
    let known = host
        .routes()
        .iter()
        .any(|r| r.target == target && r.time.is_some());
    if !known {
        let from = if host.signed(&target) { -1.0 } else { 0.0 };
        host.routes_mut().push(Route {
            target: target.clone(),
            from,
            time: Some(Wave::default()),
            ..Route::default()
        });
    }
    host.signal_ui_mut().open_bind = Some(target);
    cx.notify();
}

fn attach_new_signal<P: RouteHost>(host: &mut P, target: String, cx: &mut Context<P>) {
    let (id, _) = host.hub().add(
        Source::Band {
            lo: 30.0,
            hi: 120.0,
        },
        0.3,
    );
    persist_pool_soon(host.hub(), cx);
    attach_signal(host, target, id, cx);
}

fn begin_rename<P: SignalHost>(host: &mut P, id: u64, window: &mut Window, cx: &mut Context<P>) {
    let current = host
        .hub()
        .pool()
        .iter()
        .find(|s| s.id == id)
        .map(|s| s.name.clone())
        .unwrap_or_default();
    let input = cx.new(|cx| {
        InputState::new(window, cx)
            .placeholder_key("signal-name-placeholder", window, cx)
            .default_value(current)
    });
    let sub = cx.subscribe_in(
        &input,
        window,
        move |this: &mut P, input, event: &InputEvent, _, cx| match event {
            InputEvent::PressEnter { .. } => {
                let name = input.read(cx).value().trim().to_string();
                edit_signal(this.hub(), id, |signal| signal.name = name, cx);
                this.signal_ui_mut().rename = None;
                cx.notify();
            }
            InputEvent::Blur => {
                this.signal_ui_mut().rename = None;
                cx.notify();
            }
            _ => {}
        },
    );
    // The pencil takes the focus once its press is through, so the field's turn is after that.
    let focus = input.read(cx).focus_handle(cx);
    window.defer(cx, move |window, _| window.focus(&focus));
    host.signal_ui_mut().rename = Some((id, input, sub));
    cx.notify();
}

fn toggle_signal<P: SignalHost>(host: &mut P, id: u64, cx: &mut Context<P>) {
    let ui = host.signal_ui_mut();
    if !ui.open.remove(&id) {
        ui.open.insert(id);
    }
    cx.notify();
}

fn remove_route<P: RouteHost>(host: &mut P, index: usize, cx: &mut Context<P>) {
    if index < host.routes().len() {
        host.routes_mut().remove(index);
        cx.notify();
    }
}

fn remove_signal<P: SignalHost>(host: &mut P, id: u64, cx: &mut Context<P>) {
    host.hub().edit(|pool| pool.retain(|s| s.id != id));
    persist_pool_soon(host.hub(), cx);
    cx.notify();
}

/// The signal a new total starts on.
fn first_to_total(hub: &SignalHub, not: Option<u64>) -> u64 {
    hub.pool()
        .iter()
        .find(|s| Some(s.id) != not && s.aggregate().is_none())
        .map(|s| s.id)
        .unwrap_or(0)
}

/// Adds one and leaves it as the only one open.
fn add_signal<P: SignalHost>(host: &mut P, kind: SourceKind, cx: &mut Context<P>) {
    let of = first_to_total(host.hub(), None);
    let (id, _) = host
        .hub()
        .add(kind.source(BAND_SEED, (of, AGGREGATE_RATE)), 0.3);
    if kind == SourceKind::Trigger {
        edit_signal(host.hub(), id, |signal| signal.threshold = TRIGGER_SEED, cx);
    }

    host.signal_ui_mut().open = HashSet::from([id]);
    persist_pool_soon(host.hub(), cx);
    cx.notify();
}

/// The heading over the signals, with how to use one behind its icon and the kinds under Add.
pub fn signals_header<P: SignalHost>(host: &P, cx: &mut Context<P>) -> Div {
    let about = (!host.hub().pool().is_empty()).then(|| {
        div()
            .id("signals-about")
            .flex_none()
            .ml(tokens::SPACE_XS)
            .child(
                svg()
                    .path(icons::INFO)
                    .size(px(13.))
                    .text_color(palette::text_muted()),
            )
            .tooltip(|window, cx| {
                Tooltip::element(|_, _| div().max_w(ABOUT_W).child(rox_i18n::t!("signals-use")))
                    .build(window, cx)
            })
    });
    let title = div()
        .flex()
        .flex_row()
        .items_center()
        .child(rox_i18n::t!("panel-section-signals"))
        .children(about);

    let weak = cx.entity().downgrade();
    let add = Button::new("signal-add")
        .label(rox_i18n::t!("signal-add"))
        .icon(Icon::default().path(icons::PLUS))
        .small()
        .outline()
        .dropdown_menu(move |menu, _, _| {
            SourceKind::ALL.into_iter().fold(menu, |menu, kind| {
                let weak = weak.clone();
                menu.item(PopupMenuItem::new(kind.label()).on_click(move |_, _, cx| {
                    weak.update(cx, |this, cx| add_signal(this, kind, cx)).ok();
                }))
            })
        });

    settings_ui::block_header(title, add)
}

/// The signals, or the kinds to start from while there are none.
pub fn signals_list<P: SignalHost>(host: &P, cx: &mut Context<P>) -> Div {
    let pool = host.hub().pool();
    let list = div().flex().flex_col();
    if pool.is_empty() {
        return list
            .gap(tokens::SPACE_MD)
            .child(rox_i18n::t!("signals-intro"))
            .child(kind_rows(cx))
            .child(
                div()
                    .text_xs()
                    .text_color(palette::text_muted())
                    .child(rox_i18n::t!("signals-use")),
            );
    }

    list.gap(SECTION_GAP)
        .children(pool.iter().map(|signal| signal_block(host, signal.id, cx)))
}

/// Every kind with what it follows, a click on one adding it. A total has nothing to add up yet.
fn kind_rows<P: SignalHost>(cx: &mut Context<P>) -> Div {
    let kinds = SourceKind::ALL
        .into_iter()
        .filter(|kind| *kind != SourceKind::Aggregate);

    div().flex().flex_col().children(kinds.map(|kind| {
        div()
            .id(SharedString::from(format!("signal-kind-{}", kind as usize)))
            .flex()
            .flex_row()
            .items_center()
            .px(tokens::SPACE_SM)
            .py(tokens::SPACE_XS)
            .rounded(tokens::RADIUS)
            .cursor_pointer()
            .hover(|row| row.bg(palette::bg_control_hover()))
            .on_click(cx.listener(move |this: &mut P, _, _, cx| add_signal(this, kind, cx)))
            .child(
                svg()
                    .path(icons::PLUS)
                    .size(px(12.))
                    .flex_none()
                    .mr(tokens::SPACE_SM)
                    .text_color(palette::text_muted()),
            )
            .child(div().flex_none().w(px(110.)).child(kind.label()))
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .text_xs()
                    .text_color(palette::text_muted())
                    .child(kind.description()),
            )
    }))
}

fn signal_block<P: SignalHost>(host: &P, id: u64, cx: &mut Context<P>) -> Div {
    let pool = host.hub().pool();
    let Some(signal) = pool.iter().find(|s| s.id == id) else {
        return div();
    };
    let riders = host.routes().iter().filter(|r| r.signal == id).count();
    let open = host.signal_ui().open.contains(&id);
    let renaming = matches!(&host.signal_ui().rename, Some((rid, _, _)) if *rid == id);

    let name: AnyElement = match &host.signal_ui().rename {
        Some((rid, input, _)) if *rid == id => {
            let entity = cx.entity();
            let cell = host.signal_ui().rename_bounds.clone();
            div()
                .relative()
                .w(px(180.))
                .child(
                    canvas(
                        {
                            let cell = cell.clone();
                            move |bounds, _, _| *cell.lock().unwrap() = Some(bounds)
                        },
                        move |_, _, window, _| {
                            let cell = cell.clone();
                            let entity = entity.clone();
                            window.on_mouse_event(move |event: &MouseDownEvent, phase, _, cx| {
                                if !phase.bubble() {
                                    return;
                                }
                                let inside = cell
                                    .lock()
                                    .unwrap()
                                    .is_some_and(|b| b.contains(&event.position));
                                if inside {
                                    return;
                                }
                                entity.update(cx, |this, cx| {
                                    if this.signal_ui().rename.is_some() {
                                        this.signal_ui_mut().rename = None;
                                        cx.notify();
                                    }
                                });
                            });
                        },
                    )
                    .absolute()
                    .inset_0(),
                )
                .child(Input::new(input).small().w_full())
                .into_any_element()
        }
        _ => {
            // A named one also says what it follows.
            let follows = signal.given_name().map(|_| {
                div()
                    .flex_none()
                    .ml(tokens::SPACE_SM)
                    .text_xs()
                    .text_color(palette::text_muted())
                    .child(source_label(signal))
            });

            div()
                .flex()
                .flex_row()
                .items_center()
                .min_w_0()
                .child(div().min_w_0().truncate().child(signal_label(signal)))
                .children(follows)
                .into_any_element()
        }
    };

    let name = div()
        .flex_1()
        .min_w_0()
        .flex()
        .flex_row()
        .items_center()
        .gap(tokens::SPACE_XS)
        .child(
            svg()
                .path(if open {
                    icons::CHEVRON_DOWN
                } else {
                    icons::CHEVRON_RIGHT
                })
                .size(px(12.))
                .flex_none()
                .text_color(palette::text_muted()),
        )
        .child(name)
        .when(!renaming, |d| {
            d.cursor_pointer().on_mouse_down(
                MouseButton::Left,
                cx.listener(move |this: &mut P, _, _, cx| toggle_signal(this, id, cx)),
            )
        });
    // The meter underlines it, in place of a divider.
    let header = div().flex().flex_row().items_center().child(name).child(
        div()
            .flex_none()
            .ml(tokens::SPACE_MD)
            .flex()
            .flex_row()
            .items_center()
            .gap(tokens::SPACE_XS)
            .when(riders > 0, |d| {
                d.child(
                    div()
                        .text_xs()
                        .text_color(palette::text_faint())
                        .child(rox_i18n::t!(
                            "signal-routes-in-panel",
                            count = riders as u64
                        )),
                )
            })
            .child(
                settings_ui::icon_button(
                    icons::PENCIL,
                    false,
                    cx.listener(move |this: &mut P, _, window, cx| {
                        begin_rename(this, id, window, cx)
                    }),
                )
                .keyed(("signal-rename", id)),
            )
            .child(
                settings_ui::icon_button(
                    icons::TRASH,
                    false,
                    cx.listener(move |this: &mut P, _, _, cx| remove_signal(this, id, cx)),
                )
                .keyed(("signal-remove", id)),
            ),
    );
    div()
        .flex()
        .flex_col()
        .gap(tokens::SPACE_SM)
        .child(header)
        .child(meter(
            host.hub().clone(),
            id,
            palette::accent(),
            gate_mark(signal),
        ))
        .when(open, |d| {
            d.child(settings_ui::nested(signal_tuning(host, id, cx)))
        })
}

fn signal_tuning<P: SignalHost>(host: &P, id: u64, cx: &mut Context<P>) -> Div {
    let pool = host.hub().pool();
    let Some(signal) = pool.iter().find(|s| s.id == id) else {
        return div();
    };
    let Some(scrubs) = host.signal_ui().signal_scrubs.get(&id) else {
        return div();
    };
    let (kind, freq_lo, freq_hi) = match signal.source {
        Source::Band { lo, hi } => (SourceKind::Band, lo, hi),
        Source::Onset { lo, hi } => (SourceKind::Onset, lo, hi),
        Source::Beat { lo, hi } => (SourceKind::Beat, lo, hi),
        Source::Trigger { lo, hi } => (SourceKind::Trigger, lo, hi),
        Source::Level => (SourceKind::Level, 30.0, 120.0),
        Source::Aggregate { .. } => (SourceKind::Aggregate, 30.0, 120.0),
        Source::Track => (SourceKind::Track, 30.0, 120.0),
    };
    let smooth = signal.smooth.clamp(0.0, 1.0);
    let threshold = signal.threshold();

    let spectral = kind != SourceKind::Aggregate;
    let pulse = matches!(
        kind,
        SourceKind::Onset | SourceKind::Beat | SourceKind::Trigger | SourceKind::Track
    );
    let banded = !matches!(
        kind,
        SourceKind::Level | SourceKind::Aggregate | SourceKind::Track
    );
    div()
        .flex()
        .flex_col()
        .gap(tokens::SPACE_SM)
        .child(panel::setting_row_wrap(
            rox_i18n::t!("signal-source"),
            Some(kind.description()),
            panel::choices_shared(
                &source_choices(),
                kind,
                move |this: &mut P, kind, cx| {
                    let first_other = first_to_total(this.hub(), Some(id));
                    edit_signal(
                        this.hub(),
                        id,
                        |signal| {
                            let (lo, hi) = match signal.source {
                                Source::Band { lo, hi }
                                | Source::Onset { lo, hi }
                                | Source::Beat { lo, hi }
                                | Source::Trigger { lo, hi } => (lo, hi),
                                Source::Level | Source::Aggregate { .. } | Source::Track => {
                                    BAND_SEED
                                }
                            };
                            let (of, rate) = match signal.source {
                                Source::Aggregate { of, rate } => (of, rate),
                                _ => (first_other, AGGREGATE_RATE),
                            };
                            signal.source = kind.source((lo, hi), (of, rate));
                            if kind == SourceKind::Trigger && signal.threshold <= 0.0 {
                                signal.threshold = TRIGGER_SEED;
                            }
                        },
                        cx,
                    );
                    cx.notify();
                },
                cx,
            )
            .flex_shrink()
            .flex_wrap()
            .justify_end()
            .gap_y(px(1.)),
        ))
        .when(!spectral, |d| aggregate_rows(d, host, id, cx))
        .when(banded, |d| {
            d.child(panel::setting_row_wrap(
                rox_i18n::t!("signal-low-bound"),
                None,
                panel::value_slider_edit(
                    &scrubs.lo,
                    host.value_edit(),
                    hz_to_frac(freq_lo),
                    fmt_hz(freq_lo),
                    format!("{freq_lo:.0}"),
                    hz_to_frac,
                    move |this: &mut P, fraction, cx| {
                        edit_signal(
                            this.hub(),
                            id,
                            |signal| {
                                if let Source::Band { lo, hi }
                                | Source::Onset { lo, hi }
                                | Source::Beat { lo, hi }
                                | Source::Trigger { lo, hi } = &mut signal.source
                                {
                                    let ceil = (*hi / MIN_RATIO).max(SLIDER_MIN_HZ);
                                    *lo = frac_to_hz(fraction).clamp(SLIDER_MIN_HZ, ceil);
                                }
                            },
                            cx,
                        );
                        cx.notify();
                    },
                    cx,
                ),
            ))
            .child(panel::setting_row_wrap(
                rox_i18n::t!("signal-high-bound"),
                None,
                panel::value_slider_edit(
                    &scrubs.hi,
                    host.value_edit(),
                    hz_to_frac(freq_hi),
                    fmt_hz(freq_hi),
                    format!("{freq_hi:.0}"),
                    hz_to_frac,
                    move |this: &mut P, fraction, cx| {
                        edit_signal(
                            this.hub(),
                            id,
                            |signal| {
                                if let Source::Band { lo, hi }
                                | Source::Onset { lo, hi }
                                | Source::Beat { lo, hi }
                                | Source::Trigger { lo, hi } = &mut signal.source
                                {
                                    let floor = (*lo * MIN_RATIO).min(SLIDER_MAX_HZ);
                                    *hi = frac_to_hz(fraction).clamp(floor, SLIDER_MAX_HZ);
                                }
                            },
                            cx,
                        );
                        cx.notify();
                    },
                    cx,
                ),
            ))
        })
        .when(spectral, |d| {
            d.child(panel::setting_row_wrap(
                rox_i18n::t!("signal-response"),
                Some(if pulse {
                    rox_i18n::t!("signal-response-pulse")
                } else {
                    rox_i18n::t!("signal-response-drift")
                }),
                panel::value_slider_edit(
                    &scrubs.smooth,
                    host.value_edit(),
                    smooth,
                    rox_i18n::format::format_percent((smooth * 100.0).round() as f64),
                    format!("{}", (smooth * 100.0).round() as i32),
                    |v| v / 100.0,
                    move |this: &mut P, fraction, cx| {
                        edit_signal(
                            this.hub(),
                            id,
                            |signal| {
                                signal.smooth = fraction.clamp(0.0, 1.0);
                            },
                            cx,
                        );
                        cx.notify();
                    },
                    cx,
                ),
            ))
        })
        // A track either starts or it doesn't, so there's no level to hold it to.
        .when(spectral && kind != SourceKind::Track, |d| {
            d.child(panel::setting_row_wrap(
                rox_i18n::t!("signal-threshold"),
                Some(match kind {
                    SourceKind::Trigger => rox_i18n::t!("signal-threshold-trigger"),
                    SourceKind::Beat => rox_i18n::t!("signal-threshold-beat"),
                    _ => rox_i18n::t!("signal-threshold-gate"),
                }),
                panel::value_slider_edit(
                    &scrubs.threshold,
                    host.value_edit(),
                    threshold,
                    rox_i18n::format::format_percent((threshold * 100.0).round() as f64),
                    format!("{}", (threshold * 100.0).round() as i32),
                    |v| v / 100.0,
                    move |this: &mut P, fraction, cx| {
                        edit_signal(
                            this.hub(),
                            id,
                            |signal| {
                                signal.threshold = fraction.clamp(0.0, 1.0);
                            },
                            cx,
                        );
                        cx.notify();
                    },
                    cx,
                ),
            ))
        })
}

fn aggregate_rows<P: SignalHost>(col: Div, host: &P, id: u64, cx: &mut Context<P>) -> Div {
    let pool = host.hub().pool();
    let Some(signal) = pool.iter().find(|s| s.id == id) else {
        return col;
    };
    let Some((of, rate)) = signal.aggregate() else {
        return col;
    };
    let Some(scrubs) = host.signal_ui().signal_scrubs.get(&id) else {
        return col;
    };
    let reset = signal.reset_on_track;

    let others: Vec<(u64, String)> = pool
        .iter()
        .filter(|s| s.id != id)
        .map(|s| (s.id, signal_label(s)))
        .collect();
    let alone = others.is_empty();
    let known = others.iter().any(|(other, _)| *other == of);
    let label = others
        .iter()
        .find(|(other, _)| *other == of)
        .map(|(_, label)| label.clone())
        .unwrap_or_else(|| {
            if alone {
                rox_i18n::t!("signal-aggregate-nothing").to_string()
            } else {
                rox_i18n::t!("signal-aggregate-pick").to_string()
            }
        });
    let button = Button::new(SharedString::from(format!("aggregate-of-{id}")))
        .label(label)
        .small()
        .outline()
        .dropdown_caret(true);
    let picker = if alone {
        button.disabled(true).into_any_element()
    } else {
        let weak = cx.entity().downgrade();
        button
            .dropdown_menu(move |mut menu, _, _| {
                for (pick, label) in &others {
                    let (pick, host) = (*pick, weak.clone());
                    menu = menu.item(
                        PopupMenuItem::new(label.clone())
                            .checked(pick == of)
                            .on_click(move |_, _, cx| {
                                let Some(host) = host.upgrade() else {
                                    return;
                                };
                                host.update(cx, |this: &mut P, cx| {
                                    edit_signal(
                                        this.hub(),
                                        id,
                                        |signal| {
                                            if let Source::Aggregate { of, .. } = &mut signal.source
                                            {
                                                *of = pick;
                                            }
                                        },
                                        cx,
                                    );
                                    cx.notify();
                                });
                            }),
                    );
                }
                menu
            })
            .into_any_element()
    };

    col.child(panel::setting_row_wrap(
        rox_i18n::t!("signal-adds-up"),
        None,
        picker,
    ))
    .when(alone, |d| {
        d.child(
            div()
                .text_xs()
                .text_color(palette::text_muted())
                .child(rox_i18n::t!("signal-aggregate-alone")),
        )
    })
    .when(!alone && !known, |d| {
        d.child(
            div()
                .text_xs()
                .text_color(palette::text_muted())
                .child(rox_i18n::t!("signal-aggregate-unpicked")),
        )
    })
    .child(panel::setting_row_wrap(
        rox_i18n::t!("signal-rate"),
        Some(rox_i18n::t!("signal-rate.description")),
        panel::value_slider_edit_over(
            &scrubs.rate,
            host.value_edit(),
            rate / AGGREGATE_RATE_MAX,
            format!("{}/s", rox_i18n::format::format_float(rate as f64, 2)),
            format!("{rate:.2}"),
            1.0,
            |v| v / AGGREGATE_RATE_MAX,
            move |this: &mut P, fraction, cx| {
                edit_signal(
                    this.hub(),
                    id,
                    |signal| {
                        if let Source::Aggregate { rate, .. } = &mut signal.source {
                            *rate = (fraction * AGGREGATE_RATE_MAX).clamp(0.0, AGGREGATE_RATE_MAX);
                        }
                    },
                    cx,
                );
                cx.notify();
            },
            cx,
        ),
    ))
    .child(panel::setting_row_wrap(
        rox_i18n::t!("signal-reset-on-track"),
        Some(rox_i18n::t!("signal-reset-on-track.description")),
        toggle(
            reset,
            move |this: &mut P, on, cx| {
                edit_signal(this.hub(), id, |signal| signal.reset_on_track = on, cx);
                cx.notify();
            },
            cx,
        ),
    ))
    .child(panel::setting_row_wrap(
        rox_i18n::t!("signal-flush"),
        Some(rox_i18n::t!("signal-flush.description")),
        settings_ui::small_button(
            rox_i18n::t!("signal-flush"),
            icons::REFRESH_CW,
            false,
            cx.listener(move |this: &mut P, _, _, cx| {
                this.hub().flush(id);
                cx.notify();
            }),
        ),
    ))
}

fn gate_mark(signal: &Signal) -> Option<f32> {
    let threshold = signal.threshold();
    (threshold > 0.0).then_some(threshold)
}

#[derive(Clone, Copy, Debug, PartialEq)]
struct SpanRange {
    signed: bool,
}

impl SpanRange {
    fn of(signed: bool) -> SpanRange {
        SpanRange { signed }
    }

    fn floor(self) -> f32 {
        if self.signed { -SPAN_OVER } else { 0.0 }
    }

    fn fraction(self, value: f32) -> f32 {
        if self.signed {
            (value + 1.0) / 2.0
        } else {
            value
        }
    }

    fn value(self, fraction: f32) -> f32 {
        let value = if self.signed {
            fraction * 2.0 - 1.0
        } else {
            fraction
        };
        value.clamp(self.floor(), SPAN_OVER)
    }
}

fn span_slider<P: 'static>(
    scrub: &ScrubState,
    edit: &ValueEdit,
    value: f32,
    range: SpanRange,
    apply: impl Fn(&mut P, f32, &mut Context<P>) + Clone + 'static,
    cx: &mut Context<P>,
) -> Div {
    let shown = value.clamp(range.floor(), SPAN_OVER);
    let percent = (shown * 100.0).round();

    panel::value_slider_edit_between(
        scrub,
        edit,
        range.fraction(shown),
        rox_i18n::format::format_percent(percent as f64),
        format!("{}", percent as i32),
        [range.fraction(range.floor()), range.fraction(SPAN_OVER)],
        move |typed| range.fraction(typed / 100.0),
        move |this: &mut P, fraction, cx| apply(this, range.value(fraction), cx),
        cx,
    )
}

fn route_tuning<P: RouteHost>(host: &P, index: usize, cx: &mut Context<P>) -> Div {
    let route = &host.routes()[index];
    let Some(scrubs) = host.signal_ui().route_scrubs.get(index) else {
        return div();
    };
    let pool = host.hub().pool();
    let timed = route.time.is_some();
    let known = !timed && pool.iter().any(|s| s.id == route.signal);
    let range = SpanRange::of(host.signed(&route.target));
    let (quiet_line, loud_line) = if timed {
        (
            rox_i18n::t!("route-time-low.description"),
            rox_i18n::t!("route-time-high.description"),
        )
    } else {
        host.span_lines(&route.target).unwrap_or_else(|| {
            (
                rox_i18n::t!("route-quiet.description"),
                rox_i18n::t!("route-loud.description"),
            )
        })
    };
    let (quiet_label, loud_label) = if timed {
        (
            rox_i18n::t!("route-time-low"),
            rox_i18n::t!("route-time-high"),
        )
    } else {
        (rox_i18n::t!("route-quiet"), rox_i18n::t!("route-loud"))
    };

    let mut chips = div().flex().flex_row().flex_wrap().gap(px(1.));
    for signal in &pool {
        let id = signal.id;
        chips = chips.child(scope_chip(
            signal_label(signal),
            known && route.signal == id,
            move |this: &mut P, cx| {
                if let Some(route) = this.routes_mut().get_mut(index) {
                    route.signal = id;
                    route.time = None;
                }
                cx.notify();
            },
            cx,
        ));
    }
    chips = chips.child(scope_chip(
        rox_i18n::t!("route-new-signal").to_string(),
        false,
        move |this: &mut P, cx| {
            let (id, _) = this.hub().add(
                Source::Band {
                    lo: 30.0,
                    hi: 120.0,
                },
                0.3,
            );
            persist_pool_soon(this.hub(), cx);
            if let Some(route) = this.routes_mut().get_mut(index) {
                route.signal = id;
                route.time = None;
            }
            cx.notify();
        },
        cx,
    ));
    if host.has_clock() {
        chips = chips.child(scope_chip(
            rox_i18n::t!("route-time").to_string(),
            timed,
            move |this: &mut P, cx| {
                if let Some(route) = this.routes_mut().get_mut(index) {
                    route.time.get_or_insert_with(Wave::default);
                }
                cx.notify();
            },
            cx,
        ));
    }

    let mut col = div()
        .flex()
        .flex_col()
        .gap(tokens::SPACE_SM)
        .child(panel::setting_block(
            rox_i18n::t!("route-signal"),
            Some(rox_i18n::t!("route-signal.description")),
            None,
            chips,
        ));
    if let Some(wave) = route.time {
        col = col.child(time_rows(host, index, wave, cx));
    } else if known {
        col = col
            .child(meter(
                host.hub().clone(),
                route.signal,
                palette::accent(),
                pool.iter()
                    .find(|s| s.id == route.signal)
                    .and_then(gate_mark),
            ))
            .child(
                div()
                    .text_xs()
                    .text_color(palette::text_faint())
                    .child(rox_i18n::t!("route-shared-note")),
            )
            .child(signal_tuning(host, route.signal, cx));
    } else {
        col = col.child(
            div()
                .text_xs()
                .text_color(palette::text_muted())
                .child(rox_i18n::t!("route-signal-gone")),
        );
    }

    col.child(
        div()
            .pt(tokens::SPACE_XS)
            .text_xs()
            .text_color(palette::text_faint())
            .child(rox_i18n::t!("route-range-note")),
    )
    .child(panel::setting_row_wrap(
        quiet_label,
        Some(quiet_line),
        span_slider(
            &scrubs.from,
            host.value_edit(),
            route.from,
            range,
            move |this: &mut P, value, cx| {
                if let Some(route) = this.routes_mut().get_mut(index) {
                    route.from = value;
                }
                cx.notify();
            },
            cx,
        ),
    ))
    .child(panel::setting_row_wrap(
        loud_label,
        Some(loud_line),
        span_slider(
            &scrubs.to,
            host.value_edit(),
            route.to,
            range,
            move |this: &mut P, value, cx| {
                if let Some(route) = this.routes_mut().get_mut(index) {
                    route.to = value;
                }
                cx.notify();
            },
            cx,
        ),
    ))
    .child(curve_row(
        route.curve,
        &scrubs.power,
        host.value_edit(),
        move |this: &mut P, curve, cx| {
            if let Some(route) = this.routes_mut().get_mut(index) {
                route.curve = curve;
            }
            cx.notify();
        },
        cx,
    ))
}

const PERIOD_LOW: f32 = 0.25;
const PERIOD_HIGH: f32 = 120.0;

fn period_to_frac(seconds: f32) -> f32 {
    (seconds / PERIOD_LOW).ln() / (PERIOD_HIGH / PERIOD_LOW).ln()
}

fn frac_to_period(fraction: f32) -> f32 {
    (PERIOD_LOW * (PERIOD_HIGH / PERIOD_LOW).powf(fraction)).clamp(PERIOD_MIN, PERIOD_MAX)
}

fn time_rows<P: RouteHost>(host: &P, index: usize, wave: Wave, cx: &mut Context<P>) -> Div {
    let Some(scrubs) = host.signal_ui().route_scrubs.get(index) else {
        return div();
    };
    let edit = move |cx: &mut Context<P>, this: &mut P, f: &dyn Fn(&mut Wave)| {
        if let Some(wave) = this
            .routes_mut()
            .get_mut(index)
            .and_then(|route| route.time.as_mut())
        {
            f(wave);
        }
        cx.notify();
    };

    let period = wave.period();
    let period_slider = panel::value_slider_edit_over(
        &scrubs.period,
        host.value_edit(),
        period_to_frac(period),
        rox_i18n::t!(
            "unit-seconds",
            value = rox_i18n::format::format_float(f64::from(period), 2)
        )
        .to_string(),
        format!("{period:.2}"),
        period_to_frac(PERIOD_MAX),
        period_to_frac,
        move |this: &mut P, fraction, cx| {
            let seconds = frac_to_period(fraction);
            edit(cx, this, &|wave| wave.period = seconds)
        },
        cx,
    );

    let shapes = vec![
        (Shape::Sine, rox_i18n::t!("route-time-shape-sine")),
        (Shape::Triangle, rox_i18n::t!("route-time-shape-triangle")),
        (Shape::Saw, rox_i18n::t!("route-time-shape-saw")),
    ];
    let shape_picker = panel::picker(
        "route-time-shape",
        wave.shape,
        shapes,
        false,
        move |this: &mut P, shape, cx| edit(cx, this, &|wave| wave.shape = shape),
        cx,
    );

    let phase = wave.phase();
    let phase_slider = panel::value_slider_edit(
        &scrubs.phase,
        host.value_edit(),
        phase,
        rox_i18n::format::format_percent((phase * 100.0).round() as f64),
        format!("{}", (phase * 100.0).round() as i32),
        |v| v / 100.0,
        move |this: &mut P, fraction, cx| {
            let phase = fraction.clamp(0.0, 1.0);
            edit(cx, this, &|wave| wave.phase = phase)
        },
        cx,
    );

    div()
        .flex()
        .flex_col()
        .gap(tokens::SPACE_SM)
        .child(
            div()
                .text_xs()
                .text_color(palette::text_faint())
                .child(rox_i18n::t!("route-time-note")),
        )
        .child(panel::setting_row_wrap(
            rox_i18n::t!("route-time-period"),
            Some(rox_i18n::t!("route-time-period.description")),
            period_slider,
        ))
        .child(panel::setting_row_wrap(
            rox_i18n::t!("route-time-shape"),
            None,
            div().child(shape_picker),
        ))
        .child(panel::setting_row_wrap(
            rox_i18n::t!("route-time-phase"),
            Some(rox_i18n::t!("route-time-phase.description")),
            phase_slider,
        ))
}

#[derive(Clone, Copy, PartialEq)]
enum CurveKind {
    Linear,
    EaseIn,
    EaseOut,
    EaseInOut,
    Power,
}

const POWER_SEED: f32 = 2.0;

const POWER_LOW: f32 = 0.25;
const POWER_HIGH: f32 = 4.0;

fn power_to_frac(power: f32) -> f32 {
    (power / POWER_LOW).ln() / (POWER_HIGH / POWER_LOW).ln()
}

pub fn curve_row<P: 'static>(
    curve: Curve,
    scrub: &ScrubState,
    value_edit: &ValueEdit,
    set: impl Fn(&mut P, Curve, &mut Context<P>) + Clone + 'static,
    cx: &mut Context<P>,
) -> Div {
    let kind = match curve {
        Curve::Linear => CurveKind::Linear,
        Curve::EaseIn => CurveKind::EaseIn,
        Curve::EaseOut => CurveKind::EaseOut,
        Curve::EaseInOut => CurveKind::EaseInOut,
        Curve::Power(_) => CurveKind::Power,
    };
    let kinds = vec![
        (CurveKind::Linear, rox_i18n::t!("route-curve-linear")),
        (CurveKind::EaseIn, rox_i18n::t!("route-curve-ease-in")),
        (CurveKind::EaseOut, rox_i18n::t!("route-curve-ease-out")),
        (
            CurveKind::EaseInOut,
            rox_i18n::t!("route-curve-ease-in-out"),
        ),
        (CurveKind::Power, rox_i18n::t!("route-curve-power")),
    ];
    let pick = set.clone();
    let picker = panel::picker(
        "route-curve",
        kind,
        kinds,
        false,
        move |this: &mut P, kind, cx| {
            let curve = match kind {
                CurveKind::Linear => Curve::Linear,
                CurveKind::EaseIn => Curve::EaseIn,
                CurveKind::EaseOut => Curve::EaseOut,
                CurveKind::EaseInOut => Curve::EaseInOut,
                CurveKind::Power => match curve {
                    Curve::Power(power) => Curve::Power(power),
                    _ => Curve::Power(POWER_SEED),
                },
            };
            pick(this, curve, cx)
        },
        cx,
    );

    let mut rows = div()
        .flex()
        .flex_col()
        .gap(tokens::SPACE_SM)
        .child(panel::setting_row_wrap(
            rox_i18n::t!("route-curve"),
            Some(rox_i18n::t!("route-curve.description")),
            div().child(picker),
        ));

    if let Curve::Power(power) = curve {
        let power = if power.is_finite() {
            power.clamp(POWER_MIN, POWER_MAX)
        } else {
            1.0
        };
        rows = rows.child(panel::setting_row_wrap(
            rox_i18n::t!("route-curve-power"),
            None,
            panel::value_slider_edit_over(
                scrub,
                value_edit,
                power_to_frac(power),
                rox_i18n::format::format_float(f64::from(power), 2),
                format!("{power:.2}"),
                power_to_frac(POWER_MAX),
                power_to_frac,
                move |this: &mut P, fraction, cx| {
                    let power = (POWER_LOW * (POWER_HIGH / POWER_LOW).powf(fraction))
                        .clamp(POWER_MIN, POWER_MAX);
                    set(this, Curve::Power(power), cx)
                },
                cx,
            ),
        ));
    }

    rows
}

pub fn bindable_row<P: RouteHost>(
    host: &P,
    label: impl Into<SharedString>,
    description: Option<SharedString>,
    target: String,
    control: Div,
    cx: &mut Context<P>,
) -> Div {
    let bound = bound_to(host.routes(), &target);
    let open = host.signal_ui().open_bind.as_deref() == Some(target.as_str());
    let weak = cx.entity().downgrade();
    let menu_target = target.clone();
    let control = div()
        .flex()
        .flex_row()
        .items_center()
        .gap(tokens::SPACE_XS)
        .context_menu(move |mut menu, _, cx| {
            let Some(this) = weak.upgrade() else {
                return menu;
            };
            let pool = this.read(cx).hub().pool();
            let clock = this.read(cx).has_clock();
            for signal in &pool {
                let id = signal.id;
                let panel = weak.clone();
                let target = menu_target.clone();
                menu = menu.item(PopupMenuItem::new(signal_label(signal)).on_click(
                    move |_, _, cx| {
                        if let Some(this) = panel.upgrade() {
                            this.update(cx, |this, cx| attach_signal(this, target.clone(), id, cx));
                        }
                    },
                ));
            }
            if clock {
                let panel = weak.clone();
                let target = menu_target.clone();
                menu = menu.item(PopupMenuItem::new(rox_i18n::t!("route-time")).on_click(
                    move |_, _, cx| {
                        if let Some(this) = panel.upgrade() {
                            this.update(cx, |this, cx| attach_time(this, target.clone(), cx));
                        }
                    },
                ));
            }
            if !pool.is_empty() || clock {
                menu = menu.separator();
            }
            let panel = weak.clone();
            let target = menu_target.clone();
            menu.item(
                PopupMenuItem::new(rox_i18n::t!("signal-add"))
                    .icon(Icon::default().path(icons::PLUS))
                    .on_click(move |_, _, cx| {
                        if let Some(this) = panel.upgrade() {
                            this.update(cx, |this, cx| attach_new_signal(this, target.clone(), cx));
                        }
                    }),
            )
        })
        .child(control)
        .when(!bound.is_empty(), |d| {
            d.child(settings_ui::icon_button(
                icons::AUDIO_WAVEFORM,
                false,
                cx.listener({
                    let target = target.clone();
                    move |this: &mut P, _, _, cx| {
                        let open = this.signal_ui().open_bind.as_deref() == Some(target.as_str());
                        this.signal_ui_mut().open_bind =
                            if open { None } else { Some(target.clone()) };
                        cx.notify();
                    }
                }),
            ))
        });
    // `context_menu` keys its state on the element id path, so rows need unique ids or they share
    // one menu and swallow its clicks.
    let control = div()
        .id(SharedString::from(format!("bind-row-{target}")))
        .child(control);
    let mut row = div()
        .flex()
        .flex_col()
        .gap(tokens::SPACE_SM)
        .child(panel::setting_row_wrap(label, description, control));
    if !open {
        return row;
    }

    if bound.len() > 1 {
        row = row.child(
            div()
                .text_xs()
                .text_color(palette::text_faint())
                .child(rox_i18n::t!("canvas-route-stacked")),
        );
    }

    let last = bound.len() == 1;
    for index in bound {
        row = row.child(
            div()
                .id(SharedString::from(format!("route-block-{target}-{index}")))
                .child(route_block(host, index, last, cx)),
        );
    }
    row
}

fn bound_to(routes: &[Route], target: &str) -> Vec<usize> {
    routes
        .iter()
        .enumerate()
        .filter(|(_, route)| route.target == target)
        .map(|(index, _)| index)
        .collect()
}

fn route_block<P: RouteHost>(host: &P, index: usize, last: bool, cx: &mut Context<P>) -> Div {
    let header = settings_ui::block_header(
        div()
            .text_xs()
            .text_color(palette::text_muted())
            .child(rox_i18n::t!("route-header")),
        div()
            .flex()
            .flex_row()
            .items_center()
            .gap(tokens::SPACE_XS)
            .child(toggle(
                host.routes()[index].enabled,
                move |this: &mut P, on, cx| {
                    if let Some(route) = this.routes_mut().get_mut(index) {
                        route.enabled = on;
                    }
                    cx.notify();
                },
                cx,
            ))
            .child(settings_ui::icon_button(
                icons::TRASH,
                false,
                cx.listener(move |this: &mut P, _, _, cx| {
                    if last {
                        this.signal_ui_mut().open_bind = None;
                    }
                    remove_route(this, index, cx);
                }),
            )),
    );

    settings_ui::nested(
        div()
            .flex()
            .flex_col()
            .gap(tokens::SPACE_SM)
            .child(header)
            .child(route_tuning(host, index, cx)),
    )
}

#[cfg(test)]
mod label_tests {
    use super::*;

    #[test]
    fn a_span_is_signed_and_a_signed_slider_centres_on_zero() {
        let sway = Route {
            from: -1.0,
            to: 1.0,
            ..Route::default()
        };
        assert_eq!(span(&sway, 0.0), -1.0);
        assert_eq!(span(&sway, 0.5), 0.0);
        assert_eq!(span(&sway, 1.0), 1.0);

        let signed = SpanRange::of(true);
        assert_eq!(signed.fraction(0.0), 0.5);
        assert_eq!(signed.value(0.0), -1.0);
        assert_eq!(signed.value(signed.fraction(-0.25)), -0.25);
        assert_eq!(signed.value(signed.fraction(-9.0)), -SPAN_OVER);

        let plain = SpanRange::of(false);
        assert_eq!(plain.fraction(0.75), 0.75);
        assert_eq!(plain.value(-0.5), 0.0);
        assert_eq!(plain.value(9.0), SPAN_OVER);
    }

    #[test]
    fn a_route_lists_rows_are_matched_route_by_route() {
        let on = |target: &str| Route {
            target: target.to_string(),
            ..Route::default()
        };
        let old = [on("a"), on("b"), on("c"), on("d")];

        assert_eq!(
            matched(&old, &[on("a"), on("c"), on("d")]),
            [Some(0), Some(2), Some(3)]
        );
        assert_eq!(
            matched(&old, &[on("x"), on("a"), on("b"), on("c"), on("d")]),
            [None, Some(0), Some(1), Some(2), Some(3)]
        );
        assert_eq!(matched(&old, &[]), Vec::<Option<usize>>::new());

        let mut rows: RowStates<usize> = RowStates::default();
        rows.sync(&old);
        for (ix, row) in rows.iter_mut().enumerate() {
            *row = ix + 10;
        }
        rows.sync(&[on("b"), on("d")]);
        assert_eq!((rows.get(0), rows.get(1)), (Some(&11), Some(&13)));
    }

    fn unnamed(source: Source) -> Signal {
        Signal {
            source,
            ..Signal::default()
        }
    }

    #[test]
    fn a_default_label_is_worded_in_the_active_language() {
        let band = unnamed(Source::Band {
            lo: 30.0,
            hi: 120.0,
        });

        rox_i18n::pin_thread_locale("en-CA");
        assert_eq!(signal_label(&band), "Band 30-120 Hz");

        rox_i18n::pin_thread_locale("de");
        assert_eq!(signal_label(&band), "Band 30–120 Hz");

        rox_i18n::pin_thread_locale("ru");
        assert_eq!(signal_label(&unnamed(Source::Level)), "Уровень");
    }

    #[test]
    fn a_band_spanning_units_names_each_end() {
        let wide = unnamed(Source::Onset {
            lo: 30.0,
            hi: 1500.0,
        });

        rox_i18n::pin_thread_locale("en-CA");
        assert_eq!(signal_label(&wide), "Onset 30 Hz-1.5 kHz");

        rox_i18n::pin_thread_locale("de");
        assert_eq!(signal_label(&wide), "Onset 30 Hz–1,5 kHz");
    }

    #[test]
    fn a_beat_is_worded_apart_from_an_onset() {
        let beat = unnamed(Source::Beat {
            lo: 30.0,
            hi: 120.0,
        });

        rox_i18n::pin_thread_locale("en-CA");
        assert_eq!(signal_label(&beat), "Beat 30-120 Hz");

        rox_i18n::pin_thread_locale("ru");
        assert_eq!(signal_label(&beat), "Бит 30–120 Гц");
    }

    #[test]
    fn a_signal_the_user_named_keeps_their_name_in_every_language() {
        let named = Signal {
            name: " Kick drum ".to_string(),
            ..Signal::default()
        };

        for locale in ["en-CA", "de", "ja"] {
            rox_i18n::pin_thread_locale(locale);
            assert_eq!(signal_label(&named), "Kick drum", "{locale}");
        }
    }
}
