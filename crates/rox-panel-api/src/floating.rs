//! Cards a panel floats over its window. A window's root draws [`layer`] above its panels and
//! below its own dialogs, so a search or a prompt covers a card, while a menu opened inside a card
//! is a deferred draw and lands above everything.

use std::collections::HashMap;
use std::rc::Rc;

use gpui::{AnyElement, AnyView, App, EntityId, Global, Window, div, overlay_phase, prelude::*};

type Close = Rc<dyn Fn(&mut Window, &mut App)>;

/// A card on screen, held under the id of the panel that opened it.
#[derive(Clone)]
pub struct Floating {
    pub owner: EntityId,
    pub view: AnyView,
    pub close: Close,
}

/// The cards of each window, in the order they opened.
#[derive(Default)]
struct Floats(HashMap<u64, Vec<Floating>>);

impl Global for Floats {}

fn window_id(window: &Window) -> u64 {
    window.window_handle().window_id().as_u64()
}

pub fn show(card: Floating, window: &mut Window, cx: &mut App) {
    hide(card.owner, cx);
    cx.default_global::<Floats>()
        .0
        .entry(window_id(window))
        .or_default()
        .push(card);
    window.refresh();
}

/// Takes the card down without telling its owner, which is the one asking.
pub fn hide(owner: EntityId, cx: &mut App) {
    if !cx.has_global::<Floats>() {
        return;
    }

    cx.global_mut::<Floats>().0.retain(|_, cards| {
        cards.retain(|card| card.owner != owner);
        !cards.is_empty()
    });
}

/// The cards up in this window, the newest last.
pub fn cards<'a>(window: &Window, cx: &'a App) -> &'a [Floating] {
    cx.try_global::<Floats>()
        .and_then(|floats| floats.0.get(&window_id(window)))
        .map(Vec::as_slice)
        .unwrap_or_default()
}

/// Closes every card in the window whose owner isn't in `keep`, the newest first. No panel may be
/// mid-update.
pub fn close_except(keep: &[EntityId], window: &mut Window, cx: &mut App) {
    let closing: Vec<Close> = cards(window, cx)
        .iter()
        .rev()
        .filter(|card| !keep.contains(&card.owner))
        .map(|card| card.close.clone())
        .collect();

    for close in closing {
        close(window, cx);
    }
}

/// Closes the newest card, for an Escape pressed with the focus outside it. False when none is up.
pub fn close_newest(window: &mut Window, cx: &mut App) -> bool {
    let Some(close) = cards(window, cx).last().map(|card| card.close.clone()) else {
        return false;
    };

    close(window, cx);
    true
}

/// The window's open cards, over the whole of the element this goes in.
pub fn layer(window: &Window, cx: &App) -> Option<AnyElement> {
    let views: Vec<AnyView> = cards(window, cx)
        .iter()
        .map(|card| card.view.clone())
        .collect();
    if views.is_empty() {
        return None;
    }

    Some(overlay_phase(div().absolute().inset_0().children(views)).into_any_element())
}
