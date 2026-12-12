use super::*;

/// The window's own workspace, or the first one for a window that holds none.
fn shown_workspace(window: &Window, cx: &App) -> Option<Entity<Workspace>> {
    let windows = cx.try_global::<WorkspaceWindows>()?;

    let handle = window.window_handle();
    let own = windows
        .open
        .iter()
        .find(|w| w.handle == handle)
        .and_then(|w| typed_workspace(&w.workspace));

    own.or_else(|| {
        windows
            .open
            .iter()
            .find_map(|w| typed_workspace(&w.workspace))
    })
}

pub(crate) fn mini_showing(window: &Window, cx: &App) -> bool {
    shown_workspace(window, cx).is_some_and(|workspace| workspace.read(cx).on_mini())
}

pub(crate) fn layout_showing(window: &Window, cx: &App) -> Option<SharedString> {
    let workspace = shown_workspace(window, cx)?;
    let active = workspace.read(cx).active_layout.clone()?;

    Some(SharedString::from(active))
}

pub(crate) fn set_mini_pinned(mini: String, pinned: bool, cx: &mut App) {
    settings::set_layout_pinned(mini.clone(), pinned);

    let open: Vec<(AnyWindowHandle, Entity<Workspace>)> = cx
        .default_global::<WorkspaceWindows>()
        .open
        .iter()
        .filter_map(|w| Some((w.handle, typed_workspace(&w.workspace)?)))
        .collect();
    for (handle, workspace) in open {
        handle
            .update(cx, |_, window, cx| {
                workspace.update(cx, |workspace, cx| {
                    if workspace.active_layout.as_deref() == Some(mini.as_str()) {
                        workspace.set_pinned(pinned, window, cx);
                    }
                });
            })
            .ok();
    }
}

impl Workspace {
    pub fn set_mini_roles(&mut self, primary: Option<String>, mini: Option<String>) {
        self.primary_layout = primary;
        self.mini_layout = mini;
    }

    pub(crate) fn mini_assigned(&self) -> bool {
        self.mini_layout.is_some()
    }

    pub(crate) fn on_mini(&self) -> bool {
        self.mini_layout.is_some() && self.active_layout == self.mini_layout
    }

    pub(crate) fn controls_state(&self) -> (bool, bool, bool, bool) {
        (
            self.mini_assigned(),
            self.on_mini(),
            self.pinned,
            self.bar_stands_in,
        )
    }

    pub(crate) fn bar_stands_in(&self) -> bool {
        self.bar_stands_in
    }
}

impl Workspace {
    pub(crate) fn toggle_mini(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let target = if self.on_mini() {
            self.primary_layout.clone()
        } else {
            self.mini_layout.clone()
        };
        let Some(name) = target else {
            return;
        };

        self.through_mini(name, window, cx);
    }

    /// Goes to `name` for a layout the mini is one end of, as a click on the mini button does.
    fn through_mini(&mut self, name: String, window: &mut Window, cx: &mut Context<Self>) {
        // A macOS fullscreen Space drops the resize, so leave fullscreen and apply after the exit.
        #[cfg(target_os = "macos")]
        if window.is_fullscreen() {
            window.toggle_fullscreen();
            self.enter_mini_side_once(name, Window::is_fullscreen, window, cx);
            return;
        }

        // Windows and Wayland keep a window maximized through a resize, so restore first.
        #[cfg(not(target_os = "macos"))]
        if window.is_maximized() {
            window.zoom_window();
            self.enter_mini_side_once(name, Window::is_maximized, window, cx);
            return;
        }

        self.enter_mini_side(&name, window, cx);
    }

    pub(crate) fn switch_layout(
        &mut self,
        name: &str,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if layouts::resolve(&Settings::load(), name).is_none() {
            log::info!("workspace: no layout named {name:?} to switch to");
            return;
        }

        let target = if self.active_layout.as_deref() == Some(name) {
            match self
                .primary_layout
                .clone()
                .filter(|primary| primary != name)
            {
                Some(primary) => primary,
                None => return,
            }
        } else {
            name.to_string()
        };

        // A dock that isn't a saved layout has no working copy to keep it, so it gets the
        // menu's confirm before it's replaced.
        if self.active_layout.is_none() && !self.dock_is_empty(cx) {
            self.run_layout(target, LayoutTarget::Apply, cx);
            return;
        }

        if self.on_mini() || self.mini_layout.as_deref() == Some(target.as_str()) {
            self.through_mini(target, window, cx);
            return;
        }

        self.apply_named_layout(&target, window, cx);
        cx.notify();
    }

    fn enter_mini_side_once(
        &mut self,
        name: String,
        held: fn(&Window) -> bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        cx.spawn_in(window, async move |this, cx| {
            let mut last = None;
            for _ in 0..40 {
                cx.background_executor()
                    .timer(Duration::from_millis(50))
                    .await;
                let Ok(state) = this.update_in(cx, |_, window, _| (held(window), window.bounds()))
                else {
                    return;
                };

                match state {
                    (false, bounds) if last == Some(bounds) => break,
                    (_, bounds) => last = Some(bounds),
                }
            }

            this.update_in(cx, |this, window, cx| {
                this.enter_mini_side(&name, window, cx)
            })
            .ok();
        })
        .detach();
    }

    fn enter_mini_side(&mut self, name: &str, window: &mut Window, cx: &mut Context<Self>) {
        let leaving = self.active_layout.clone();
        let here = LayoutPlacement {
            origin: self.placement_origin(window, cx),
            pinned: self.pinned(window, cx),
        };
        let Some(resized) = self.apply_named_layout_sized(name, true, window, cx) else {
            return;
        };

        if let Some(leaving) = leaving {
            settings::save_layout_placement(leaving, here);
        }

        let arriving = Settings::load()
            .windows
            .placements
            .get(name)
            .copied()
            .unwrap_or_default();
        if let Some(origin) = arriving.origin {
            placement::move_to(window, gpui::point(px(origin.x), px(origin.y)), resized, cx);
        }
        self.pinned = arriving.pinned;
        placement::set_pinned(window, arriving.pinned, cx);

        self.save_layout_soon(window, cx);
        cx.notify();
    }

    pub(crate) fn pinned(&self, window: &Window, cx: &App) -> bool {
        placement::pinned(window, cx).unwrap_or(self.pinned)
    }

    pub(crate) fn toggle_pin(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let pinned = !self.pinned(window, cx);
        self.set_pinned(pinned, window, cx);
        if let Some(active) = self.active_layout.clone() {
            settings::set_layout_pinned(active, pinned);
        }
    }

    fn set_pinned(&mut self, pinned: bool, window: &mut Window, cx: &mut Context<Self>) {
        self.pinned = pinned;
        placement::set_pinned(window, pinned, cx);
        self.save_layout_soon(window, cx);
        cx.notify();
    }

    pub(crate) fn restore_placement(
        &mut self,
        saved: Option<WindowState>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let origin = saved
            .filter(|w| !w.maximized)
            .map(|w| gpui::point(px(w.x), px(w.y)));
        let pinned = saved.is_some_and(|w| w.pinned);
        self.pinned = pinned;
        placement::restore(window, origin, pinned, cx);
    }

    pub(super) fn placement_origin(&self, window: &Window, cx: &App) -> Option<WindowOrigin> {
        if window.is_maximized() || window.is_fullscreen() {
            return None;
        }

        let origin = placement::origin(window, cx)?;
        Some(WindowOrigin {
            x: origin.x.into(),
            y: origin.y.into(),
        })
    }
}

impl Workspace {
    pub(super) fn mini_button(&self, cx: &mut Context<Self>) -> Option<impl IntoElement + use<>> {
        self.mini_layout.as_ref()?;

        let (icon, tip) = if self.on_mini() {
            (icons::MAXIMIZE, rox_i18n::t!("workspace-mini-tip-back"))
        } else {
            (icons::MINIMIZE, rox_i18n::t!("workspace-mini-tip-shrink"))
        };
        Some(
            panel::Tip::keyed("mini-toggle", tip).apply(
                div()
                    .h_full()
                    .px(tokens::SPACE_MD)
                    .flex()
                    .items_center()
                    .cursor_pointer()
                    .hover(|d| d.bg(palette::bg_menu_hover()))
                    .on_mouse_down(
                        MouseButton::Left,
                        cx.listener(|this, _, window, cx| this.toggle_mini(window, cx)),
                    )
                    .child(
                        svg()
                            .path(icon)
                            .size(px(14.))
                            .text_color(palette::text_muted()),
                    ),
            ),
        )
    }
}
