use std::collections::{HashMap, HashSet};
use std::rc::Rc;
use std::time::Duration;

use gpui::{
    Animation, AnimationExt as _, AnyElement, AnyWindowHandle, App, ClipboardItem, Context,
    ElementId, Entity, Global, Pixels, Render, SharedString, Window, div, ease_out_quint,
    overlay_phase, prelude::*, px,
};
use rox_core::settings::{ToastSide, declared};
use rox_design::assets::icons;
use rox_design::{palette, tokens};
use rox_panel_kit::ui::{icon_button, small_button};

use crate::panel::Tone;

fn lifetime(tone: Tone) -> Duration {
    match tone {
        Tone::Warn => Duration::from_secs(8),
        _ => Duration::from_secs(5),
    }
}

const TICK: Duration = Duration::from_millis(100);

const MAX_SHOWN: usize = 10;

const WIDTH: Pixels = px(380.);

/// Clears the title bar and its buttons for toasts at the top.
const BAR: Pixels = px(32.);

/// How far a toast stays off the window's edge for its corner to clear a rounded one, `side`
/// being its gap to the nearer side.
fn clearance(radius: Pixels, side: Option<Pixels>) -> Pixels {
    let radius = f32::from(radius);

    px(match side {
        Some(side) => {
            let short = (radius - f32::from(side)).max(0.);
            radius - (radius * radius - short * short).max(0.).sqrt()
        }

        // In the corner itself, with the same gap to both edges.
        None => radius * (1. - std::f32::consts::FRAC_1_SQRT_2),
    })
}

type Run = Rc<dyn Fn(&mut Window, &mut App)>;

struct Action {
    label: SharedString,
    icon: &'static str,
    run: Run,
}

pub struct Toast {
    tone: Tone,
    title: Option<SharedString>,
    message: SharedString,
    key: Option<SharedString>,
    pinned: bool,
    actions: Vec<Action>,
}

impl Toast {
    pub fn new(tone: Tone, message: impl Into<SharedString>) -> Self {
        Self {
            tone,
            title: None,
            message: message.into(),
            key: None,
            pinned: tone == Tone::Bad,
            actions: Vec::new(),
        }
    }

    pub fn title(mut self, title: impl Into<SharedString>) -> Self {
        self.title = Some(title.into());
        self
    }

    pub fn key(mut self, key: impl Into<SharedString>) -> Self {
        self.key = Some(key.into());
        self
    }

    pub fn pinned(mut self, pinned: bool) -> Self {
        self.pinned = pinned;
        self
    }

    pub fn action(
        mut self,
        label: impl Into<SharedString>,
        icon: &'static str,
        run: impl Fn(&mut Window, &mut App) + 'static,
    ) -> Self {
        self.actions.push(Action {
            label: label.into(),
            icon,
            run: Rc::new(run),
        });
        self
    }

    pub fn show(self, window: &mut Window, cx: &mut App) {
        let stack = stack_for(window, cx);
        stack.update(cx, |stack, cx| stack.push(self, cx));

        window.refresh();
    }

    pub fn post(self, origin: AnyWindowHandle, cx: &mut App) {
        let mut open = cx.windows();
        open.retain(|handle| !crate::share::mirror_window(handle.window_id()));
        let target = [Some(origin), cx.active_window()]
            .into_iter()
            .flatten()
            .chain(open.iter().copied())
            .find(|handle| open.contains(handle));

        let Some(target) = target else {
            log::info!("toast dropped, no window is open: {}", self.message);
            return;
        };

        target
            .update(cx, |_, window, cx| self.show(window, cx))
            .ok();
    }
}

pub fn copy(text: impl Into<String>, window: &mut Window, cx: &mut App) {
    cx.write_to_clipboard(ClipboardItem::new_string(text.into()));
    copied().show(window, cx);
}

pub fn copied() -> Toast {
    Toast::new(Tone::Good, rox_i18n::t!("toast-copied")).key("copied")
}

/// Keeps a window's toasts out of the frames it draws while `held`, for frames that are read
/// back as a picture of the window's content.
pub fn hold(window: &Window, held: bool, cx: &mut App) {
    let id = window_id(window);
    let set = &mut cx.default_global::<Held>().0;
    match held {
        true => set.insert(id),
        false => set.remove(&id),
    };
}

#[derive(Default)]
struct Held(HashSet<u64>);

impl Global for Held {}

pub fn layer(window: &Window, cx: &App) -> Option<AnyElement> {
    let id = window_id(window);
    if cx
        .try_global::<Held>()
        .is_some_and(|held| held.0.contains(&id))
    {
        return None;
    }

    let stack = cx.try_global::<Stacks>()?.0.get(&id)?;
    if stack.read(cx).items.is_empty() {
        return None;
    }

    let place = declared::TOAST_PLACE.now();
    let radii = gpui_component::window_corner_radii(window);
    let radius = match (place.is_top(), place.side()) {
        (true, ToastSide::Left) => radii.top_left,
        (true, _) => radii.top_right,
        (false, ToastSide::Left) => radii.bottom_left,
        (false, _) => radii.bottom_right,
    };
    let side = (place.side() == ToastSide::Center)
        .then(|| (window.viewport_size().width - WIDTH).max(px(0.)) / 2.);
    let off = clearance(radius, side).max(tokens::SPACE_MD);

    Some(
        overlay_phase(
            div()
                .absolute()
                .map(|d| match place.is_top() {
                    true => d.top(off.max(BAR + tokens::SPACE_SM)),
                    false => d.bottom(off),
                })
                .map(|d| match place.side() {
                    ToastSide::Left => d.left(off),
                    ToastSide::Center => d.left_0().right_0().flex().justify_center(),
                    ToastSide::Right => d.right(off),
                })
                .child(stack.clone()),
        )
        .into_any_element(),
    )
}

#[derive(Default)]
struct Stacks(HashMap<u64, Entity<ToastStack>>);

impl Global for Stacks {}

fn window_id(window: &Window) -> u64 {
    window.window_handle().window_id().as_u64()
}

fn stack_for(window: &Window, cx: &mut App) -> Entity<ToastStack> {
    let id = window_id(window);
    if let Some(stack) = cx.try_global::<Stacks>().and_then(|s| s.0.get(&id)) {
        return stack.clone();
    }

    let open: HashSet<u64> = cx
        .windows()
        .iter()
        .map(|handle| handle.window_id().as_u64())
        .collect();

    let stack = cx.new(|_| ToastStack::default());
    let stacks = cx.default_global::<Stacks>();
    stacks.0.retain(|id, _| open.contains(id));
    stacks.0.insert(id, stack.clone());

    stack
}

#[derive(Default)]
struct ToastStack {
    items: Vec<Item>,
    next_id: u64,
    ticking: bool,
}

struct Item {
    id: u64,
    toast: Toast,
    left: Duration,
    hovered: bool,
    closing: bool,
}

impl ToastStack {
    fn push(&mut self, toast: Toast, cx: &mut Context<Self>) {
        if let Some(key) = &toast.key {
            self.items
                .retain(|item| item.toast.key.as_ref() != Some(key));
        }

        self.next_id += 1;
        self.items.push(Item {
            id: self.next_id,
            left: lifetime(toast.tone),
            toast,
            hovered: false,
            closing: false,
        });

        let over = self.items.len().saturating_sub(MAX_SHOWN);
        self.items.drain(..over);

        self.start_ticking(cx);
        cx.notify();
    }

    fn start_ticking(&mut self, cx: &mut Context<Self>) {
        if self.ticking {
            return;
        }
        self.ticking = true;

        cx.spawn(async move |this, cx| {
            loop {
                cx.background_executor().timer(TICK).await;

                let counting = this.update(cx, |this, cx| this.tick(cx)).unwrap_or(false);
                if !counting {
                    break;
                }
            }
        })
        .detach();
    }

    fn tick(&mut self, cx: &mut Context<Self>) -> bool {
        let mut expired = Vec::new();

        for item in self.items.iter_mut() {
            if item.toast.pinned || item.closing || item.hovered {
                continue;
            }

            item.left = item.left.saturating_sub(TICK);
            if item.left.is_zero() {
                expired.push(item.id);
            }
        }

        for id in expired {
            self.dismiss(id, cx);
        }

        self.ticking = self
            .items
            .iter()
            .any(|item| !item.toast.pinned && !item.closing);
        self.ticking
    }

    fn dismiss(&mut self, id: u64, cx: &mut Context<Self>) {
        let Some(item) = self
            .items
            .iter_mut()
            .find(|item| item.id == id && !item.closing)
        else {
            return;
        };

        if rox_core::settings::reduce_motion() {
            self.items.retain(|item| item.id != id);
            cx.notify();
            return;
        }

        item.closing = true;
        cx.notify();

        cx.spawn(async move |this, cx| {
            cx.background_executor()
                .timer(Duration::from_secs_f32(tokens::EASE_SECS))
                .await;

            this.update(cx, |this, cx| {
                this.items.retain(|item| item.id != id);
                cx.notify();
            })
            .ok();
        })
        .detach();
    }

    fn set_hovered(&mut self, id: u64, hovered: bool) {
        if let Some(item) = self.items.iter_mut().find(|item| item.id == id) {
            item.hovered = hovered;
        }
    }

    fn card(&self, item: &Item, cx: &mut Context<Self>) -> AnyElement {
        let id = item.id;
        let toast = &item.toast;
        let stack = cx.weak_entity();

        // Through the weak handle: an action may raise a toast of its own, which updates this stack
        // while a listener would still hold it.
        let actions: Vec<_> = toast
            .actions
            .iter()
            .enumerate()
            .map(|(n, action)| {
                let (run, stack) = (action.run.clone(), stack.clone());

                small_button(
                    action.label.clone(),
                    action.icon,
                    false,
                    move |_, window, cx| {
                        run(window, cx);
                        stack.update(cx, |stack, cx| stack.dismiss(id, cx)).ok();
                    },
                )
                .keyed(ElementId::NamedInteger(
                    format!("toast-action-{n}").into(),
                    id,
                ))
            })
            .collect();

        let close = icon_button(
            icons::CLOSE,
            false,
            cx.listener(move |this, _, _, cx| this.dismiss(id, cx)),
        )
        .keyed(ElementId::NamedInteger("toast-close".into(), id));

        let card = div()
            .id(ElementId::NamedInteger("toast".into(), id))
            .group("toast")
            .occlude()
            .relative()
            .w(WIDTH)
            .p(tokens::SPACE_MD)
            .flex()
            .flex_col()
            .gap(tokens::SPACE_SM)
            .bg(palette::bg_menu_opaque())
            .border_1()
            .border_color(palette::border())
            .rounded(tokens::RADIUS)
            .shadow_md()
            .on_hover(cx.listener(move |this, hovered: &bool, _, _| {
                this.set_hovered(id, *hovered);
            }))
            .child(body(toast.tone, toast.title.clone(), toast.message.clone()))
            .when(!actions.is_empty(), |card| {
                card.child(
                    div()
                        .flex()
                        .flex_row()
                        .flex_wrap()
                        .gap(tokens::SPACE_SM)
                        .pl(px(16.) + tokens::SPACE_SM)
                        .children(actions),
                )
            })
            .child(
                div()
                    .absolute()
                    .top(tokens::SPACE_SM)
                    .right(tokens::SPACE_SM)
                    .when(!toast.pinned, |x| {
                        x.invisible().group_hover("toast", |x| x.visible())
                    })
                    .child(close),
            );

        if rox_core::settings::reduce_motion() {
            return card.into_any_element();
        }

        let closing = item.closing;
        let place = declared::TOAST_PLACE.now();
        let phase = if closing { "toast-out" } else { "toast-in" };

        card.with_animation(
            ElementId::NamedInteger(phase.into(), id),
            Animation::new(Duration::from_secs_f32(tokens::EASE_SECS))
                .with_easing(ease_out_quint()),
            move |card, delta| {
                // In from the edge it's at, and out to its side.
                let out = match place.side() {
                    ToastSide::Left => px(-48.),
                    ToastSide::Center => px(0.),
                    ToastSide::Right => px(48.),
                };
                let from = if place.is_top() { px(-24.) } else { px(24.) };

                if closing {
                    card.left(out * delta).opacity(1. - delta)
                } else {
                    card.top(from * (1. - delta)).opacity(delta)
                }
            },
        )
        .into_any_element()
    }
}

impl Render for ToastStack {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let cards: Vec<_> = self.items.iter().map(|item| self.card(item, cx)).collect();

        div()
            .flex()
            .map(|d| match declared::TOAST_PLACE.now().is_top() {
                true => d.flex_col_reverse(),
                false => d.flex_col(),
            })
            .items_end()
            .gap(tokens::SPACE_SM)
            .children(cards)
    }
}

fn body(tone: Tone, title: Option<SharedString>, message: SharedString) -> AnyElement {
    let (headline, reason) = match title {
        Some(title) => (title, Some(message)),
        None => (message, None),
    };

    let head = div()
        .flex()
        .flex_row()
        .items_center()
        .gap(tokens::SPACE_SM)
        .child(
            gpui::svg()
                .path(tone.icon())
                .size_4()
                .flex_none()
                .text_color(tone.color()),
        )
        // Sized off the row: a bare zero minimum reads as min-content, one glyph per line.
        .child(
            div()
                .flex_1()
                .min_w_0()
                .text_color(palette::text_bright())
                .child(headline),
        );

    div()
        .flex()
        .flex_col()
        .gap(tokens::SPACE_XS)
        .pr(px(24.))
        .text_sm()
        .child(head)
        .children(reason.map(|reason| {
            div()
                .pl(px(16.) + tokens::SPACE_SM)
                .text_color(palette::text_muted())
                .child(reason)
        }))
        .into_any_element()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_toast_clears_a_rounded_corner() {
        assert_eq!(clearance(px(0.), None), px(0.));

        // The corner of the card lands on the curve: as far from its centre as the radius.
        let off = f32::from(clearance(px(100.), None));
        assert!((100. - off).hypot(100. - off) - 100. < 0.01);

        let off = f32::from(clearance(px(100.), Some(px(40.))));
        assert!(((100. - off).hypot(60.) - 100.).abs() < 0.01);
        assert_eq!(clearance(px(100.), Some(px(150.))), px(0.));
    }
}
