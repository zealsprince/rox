use super::*;

/// gpui starts a drag after two pixels, so without this gate a slipped grab lights the drop zones.
const DROP_REVEAL_DISTANCE: f32 = 24.0;

const DROP_ZONE_HEIGHT: f32 = 96.0;

pub(super) struct DropReveal {
    origin: Point<Pixels>,
    revealed: bool,
}

impl Workspace {
    pub fn open_paths(
        &mut self,
        mode: rox_library::open_files::LaunchMode,
        paths: Vec<PathBuf>,
        cx: &mut Context<Self>,
    ) {
        play_launch_paths(&self.state, mode, paths, cx);
    }

    fn play_dropped(&mut self, paths: Vec<PathBuf>, window: &mut Window, cx: &mut Context<Self>) {
        let paths = self.open_dropped_documents(paths, window, cx);
        self.play_keys(loose_keys(paths), cx);
    }

    fn open_dropped_documents(
        &mut self,
        paths: Vec<PathBuf>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Vec<PathBuf> {
        let (documents, rest) = rox_library::open_files::split_documents(paths);
        crate::documents::open_in(self, documents, window, cx);
        rest
    }

    fn play_keys(&mut self, keys: Vec<TrackKey>, cx: &mut Context<Self>) {
        if keys.is_empty() {
            return;
        }
        self.state
            .player
            .update(cx, |player, cx| player.play_now(keys, cx));
    }

    fn queue_dropped(&mut self, paths: Vec<PathBuf>, window: &mut Window, cx: &mut Context<Self>) {
        let paths = self.open_dropped_documents(paths, window, cx);
        self.queue_keys(loose_keys(paths), cx);
    }

    fn queue_keys(&mut self, keys: Vec<TrackKey>, cx: &mut Context<Self>) {
        if keys.is_empty() {
            return;
        }
        self.state
            .player
            .update(cx, |player, cx| player.enqueue(keys, cx));
    }

    pub(super) fn drop_zones_overlay(
        &mut self,
        window: &Window,
        cx: &mut Context<Self>,
    ) -> Option<AnyElement> {
        let external = cx.active_drag_is::<ExternalPaths>();
        if !external && !cx.active_drag_is::<PlayDrag>() {
            self.drop_reveal = None;
            return None;
        }
        let pointer = window.mouse_position();
        let reveal = self.drop_reveal.get_or_insert(DropReveal {
            origin: pointer,
            revealed: external,
        });
        if !reveal.revealed {
            let travelled = (pointer - reveal.origin).magnitude();
            reveal.revealed = travelled >= palette::scaled_px(DROP_REVEAL_DISTANCE).to_f64();
        }
        if !reveal.revealed {
            return None;
        }

        let inert = self.dock.read(cx).accepts_drop_at(pointer, cx);

        Some(
            div()
                .absolute()
                .inset_0()
                .flex()
                .flex_col()
                .justify_end()
                .p(tokens::SPACE_MD)
                .bg(rgba(0x00000033))
                .child(
                    div()
                        .h(palette::scaled_px(DROP_ZONE_HEIGHT))
                        .flex()
                        .flex_row()
                        .gap(tokens::SPACE_MD)
                        .child(self.drop_zone(
                            rox_i18n::t!("workspace-drop-play-now"),
                            icons::PLAY,
                            true,
                            inert,
                            cx,
                        ))
                        .child(self.drop_zone(
                            rox_i18n::t!("workspace-drop-add-queue"),
                            icons::LIST_MUSIC,
                            false,
                            inert,
                            cx,
                        )),
                )
                .into_any_element(),
        )
    }

    fn drop_zone(
        &self,
        label: impl Into<SharedString>,
        icon: &'static str,
        play_now: bool,
        inert: bool,
        cx: &mut Context<Self>,
    ) -> Div {
        let card = div()
            .flex_1()
            .h_full()
            .flex()
            .flex_col()
            .items_center()
            .justify_center()
            .gap(tokens::SPACE_SM)
            .rounded(tokens::RADIUS)
            .border_2();

        if inert {
            return card
                .border_color(palette::alpha(palette::border_light(), 0x55))
                .bg(palette::alpha(palette::bg_menu_opaque(), 0x66))
                .text_color(palette::text_faint())
                .child(Icon::default().path(icon))
                .child(div().text_lg().child(label.into()));
        }

        let card = card
            .occlude()
            .border_color(palette::border_light())
            .bg(palette::bg_menu_opaque())
            .text_color(palette::text_muted())
            .child(Icon::default().path(icon))
            .child(div().text_lg().child(label.into()))
            .drag_over::<ExternalPaths>(|style, _, _, _| {
                style
                    .border_color(palette::accent())
                    .bg(palette::bg_control_hover_opaque())
            })
            .drag_over::<PlayDrag>(|style, _, _, _| {
                style
                    .border_color(palette::accent())
                    .bg(palette::bg_control_hover_opaque())
            });

        if play_now {
            card.on_drop(cx.listener(|this, paths: &ExternalPaths, window, cx| {
                this.play_dropped(paths.paths().to_vec(), window, cx);
            }))
            .on_drop(cx.listener(|this, drag: &PlayDrag, _, cx| {
                this.play_keys(drag.keys.to_vec(), cx);
            }))
        } else {
            card.on_drop(cx.listener(|this, paths: &ExternalPaths, window, cx| {
                this.queue_dropped(paths.paths().to_vec(), window, cx);
            }))
            .on_drop(cx.listener(|this, drag: &PlayDrag, _, cx| {
                this.queue_keys(drag.keys.to_vec(), cx);
            }))
        }
    }
}
