//! The titlebar a window draws when the compositor won't, as on Wayland without
//! `zxdg_decoration_manager_v1` (GNOME's mutter).

use gpui::{
    AnyElement, AnyView, App, Context, Entity, EntityId, MouseButton, MouseDownEvent, Render,
    SharedString, Window, WindowDecorations, div, prelude::*, px,
};
use rox_core::settings::{self, ChromeSide, ChromeStyle};
use rox_design::{palette, tokens};
use rox_panel_kit::{chrome_missing, icon_controls, resize_grips, titlebar_press, traffic_lights};

use crate::actions::CloseWindow;

const BAR_HEIGHT: gpui::Pixels = px(32.);

pub fn framed(
    asked: WindowDecorations,
    body: AnyElement,
    window: &Window,
    player: Option<EntityId>,
    close: impl Fn(&MouseDownEvent, &mut Window, &mut App) + 'static,
) -> AnyElement {
    let grips = resize_grips(window);

    let strip = chrome_missing(asked, window).then(|| {
        let title = window_title(window);
        let strip = move || titlebar(title, window, close).into_any_element();
        match player {
            Some(player) => rox_panel_kit::window_body(player, strip).into_any_element(),
            None => strip(),
        }
    });

    if strip.is_none() && grips.is_none() {
        return body;
    }

    let has_strip = strip.is_some();

    div()
        .relative()
        .size_full()
        .when(has_strip, |d| d.pt(BAR_HEIGHT))
        .child(body)
        .children(strip.map(|strip| div().absolute().top_0().left_0().right_0().child(strip)))
        .children(grips)
        .into_any_element()
}

fn titlebar(
    title: SharedString,
    window: &Window,
    close: impl Fn(&MouseDownEvent, &mut Window, &mut App) + 'static,
) -> gpui::Div {
    let side = settings::chrome_side();

    let buttons = div()
        .flex()
        .items_center()
        .map(|d| match settings::chrome_style() {
            ChromeStyle::Icons => d
                .gap(tokens::SPACE_XS)
                .children(icon_controls(window, close)),
            ChromeStyle::Traffic => d
                .gap(tokens::SPACE_SM)
                .children(traffic_lights(window, close)),
        });

    // gpui hands a mouse down to every hitbox under it, so a strip handler would start a move on a
    // click on close.
    let label = div()
        .flex_1()
        .min_w_0()
        .h_full()
        .flex()
        .items_center()
        .text_sm()
        .text_color(palette::text_muted())
        .truncate()
        .on_mouse_down(MouseButton::Left, titlebar_press)
        .child(title);

    div()
        .flex()
        .items_center()
        .flex_shrink_0()
        .h(BAR_HEIGHT)
        .px(tokens::SPACE_SM)
        .gap(tokens::SPACE_SM)
        .bg(palette::bg_menubar())
        .map(|d| match side {
            ChromeSide::Left => d.child(buttons).child(label),
            ChromeSide::Right => d.child(label).child(buttons),
        })
}

pub struct Framed {
    inner: AnyView,
}

impl Render for Framed {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let asked = if settings::bare_child_windows() && !settings::child_titlebar() {
            WindowDecorations::Client
        } else {
            WindowDecorations::Server
        };

        let player = crate::panel::shader::window_player(window, cx)
            .map(|player| player.entity_id())
            .or_else(palette::focused_player);

        let inner = self.inner.clone().into_any_element();
        let inner = match player {
            Some(player) => rox_panel_kit::window_body(player, || inner).into_any_element(),
            None => inner,
        };

        let body = framed(asked, inner, window, player, |_, window, cx| {
            crate::windows::close(window, cx)
        });

        let floor = match player {
            Some(player) => palette::tinted(palette::window_tint(player), palette::backdrop_floor),
            None => palette::backdrop_floor(),
        };

        div()
            .relative()
            .size_full()
            // The app-wide handler closes the active window, which isn't always the one keyed.
            .on_action(|_: &CloseWindow, window, cx| crate::windows::close(window, cx))
            .bg(floor)
            .child(body)
            .children(crate::toast::layer(window, cx))
    }
}

pub fn wrap<V: 'static + Render>(view: Entity<V>, cx: &mut App) -> Entity<Framed> {
    cx.new(|_| Framed { inner: view.into() })
}

fn window_title(window: &Window) -> SharedString {
    let id = window.window_handle().window_id().as_u64();
    crate::windows::window_title(id)
        .map(SharedString::from)
        .unwrap_or_else(|| "rox".into())
}

#[cfg(test)]
mod tests {
    use std::path::{Path, PathBuf};

    fn rust_sources(dir: &Path, out: &mut Vec<PathBuf>) {
        for entry in std::fs::read_dir(dir).unwrap().flatten() {
            let path = entry.path();
            if path.is_dir() {
                rust_sources(&path, out);
            } else if path.extension().is_some_and(|ext| ext == "rs") {
                out.push(path);
            }
        }
    }

    #[test]
    fn every_window_opens_through_the_framed_helpers() {
        let crates = Path::new(env!("CARGO_MANIFEST_DIR")).join("..");
        let mut sources = Vec::new();
        rust_sources(&crates, &mut sources);

        let opens = [".open", "_window("].concat();
        // A sent panel's window is never shown, and chrome would be drawn into what it sends.
        let allowed = [
            "rox-panel-api/src/panel.rs",
            "rox/src/main.rs",
            "rox/src/share/send.rs",
        ];

        for path in &sources {
            let text = std::fs::read_to_string(path).unwrap();
            let shown = path.to_string_lossy().replace('\\', "/");
            let calls = text.matches(opens.as_str()).count();
            if calls == 0 {
                continue;
            }

            assert!(
                allowed.iter().any(|ok| shown.ends_with(ok)),
                "{shown} opens a window outside panel::open_child_window and friends"
            );

            if shown.ends_with("rox-panel-api/src/panel.rs") {
                assert_eq!(
                    calls,
                    text.matches("fallback_chrome::wrap(").count(),
                    "a window in panel.rs opens without fallback_chrome::wrap"
                );
            }
        }
    }
}
