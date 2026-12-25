use gpui::{AnyWindowHandle, App, Context, Entity, Global, WeakEntity, Window};
use gpui_component::input::InputState;

#[derive(Default)]
struct Keyed(Vec<(WeakEntity<InputState>, AnyWindowHandle, &'static str)>);

impl Global for Keyed {}

pub trait PlaceholderKey {
    fn placeholder_key(
        self,
        key: &'static str,
        window: &Window,
        cx: &mut Context<InputState>,
    ) -> Self;
}

impl PlaceholderKey for InputState {
    fn placeholder_key(
        self,
        key: &'static str,
        window: &Window,
        cx: &mut Context<InputState>,
    ) -> Self {
        let input = cx.weak_entity();
        let held = &mut cx.default_global::<Keyed>().0;

        held.retain(|(input, _, _)| input.upgrade().is_some());
        held.push((input, window.window_handle(), key));

        self.placeholder(rox_i18n::t!(key))
    }
}

/// Swaps an input's hint for the one under `key`.
pub fn set_placeholder_key(
    input: &Entity<InputState>,
    key: &'static str,
    window: &mut Window,
    cx: &mut App,
) {
    for (held, _, at) in &mut cx.default_global::<Keyed>().0 {
        if held == input {
            *at = key;
        }
    }

    input.update(cx, |input, cx| {
        input.set_placeholder(rox_i18n::t!(key), window, cx)
    });
}

pub fn reword_placeholders(cx: &mut App) {
    let held = std::mem::take(&mut cx.default_global::<Keyed>().0);
    let mut kept = Vec::with_capacity(held.len());

    for (input, window, key) in held {
        let Some(entity) = input.upgrade() else {
            continue;
        };

        let text = rox_i18n::t!(key);
        let reworded = window.update(cx, |_, window, cx| {
            entity.update(cx, |input, cx| input.set_placeholder(text, window, cx));
        });
        if reworded.is_ok() {
            kept.push((input, window, key));
        }
    }

    cx.default_global::<Keyed>().0.extend(kept);
}
