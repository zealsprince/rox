use super::*;

use crate::workspaces::part_moved;

impl Workspace {
    pub(crate) fn dock_is_one_canvas(&self, cx: &App) -> bool {
        fn leaves(node: &Arc<dyn PanelView>, cx: &App, out: &mut Vec<Arc<dyn PanelView>>) {
            let view = node.view();
            if let Ok(stack) = view.clone().downcast::<StackPanel>() {
                for child in stack.read(cx).panels() {
                    leaves(child, cx, out);
                }
                return;
            }
            if let Ok(tabs) = view.downcast::<TabPanel>() {
                out.extend(tabs.read(cx).panels().iter().cloned());
            }
        }

        let mut panels = Vec::new();
        leaves(&self.dock.read(cx).items().view(), cx, &mut panels);
        matches!(panels.as_slice(), [only] if only.panel_name(cx) == crate::panels::canvas::PANEL_NAME)
    }

    pub(super) fn canvas_tabs(&self, cx: &App) -> Option<Entity<TabPanel>> {
        fn first(node: &Arc<dyn PanelView>, cx: &App) -> Option<Entity<TabPanel>> {
            let view = node.view();
            if let Ok(tabs) = view.clone().downcast::<TabPanel>() {
                return Some(tabs);
            }
            let stack = view.downcast::<StackPanel>().ok()?;
            stack
                .read(cx)
                .panels()
                .iter()
                .find_map(|child| first(child, cx))
        }

        if !self.dock_is_one_canvas(cx) {
            return None;
        }
        let grids: Vec<_> = self.docks(cx).into_iter().skip(1).collect();
        let largest = grids
            .iter()
            .filter_map(|grid| grid.read(cx).largest_group(cx));
        if let Some(tabs) = TabPanel::largest(largest, cx) {
            return Some(tabs);
        }

        let root = grids.first()?.read(cx).items().view();
        let direct = root.view().downcast::<StackPanel>().ok().and_then(|stack| {
            stack
                .read(cx)
                .panels()
                .iter()
                .find_map(|child| child.view().downcast::<TabPanel>().ok())
        });

        direct.or_else(|| first(&root, cx))
    }

    pub(crate) fn convert_layout_to_canvas(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let refusal = if self.dock_is_one_canvas(cx) {
            Some("workspace-convert-already")
        } else if self.dock_is_empty(cx) {
            Some("workspace-convert-empty")
        } else {
            None
        };

        match refusal {
            Some(key) => {
                window.activate_window();
                Toast::new(Tone::Info, rox_i18n::t!(key)).show(window, cx);
            }
            None => self.raise_confirm(LayoutDialog::ConfirmConvert, window, cx),
        }
    }

    pub(super) fn convert_confirmed(
        &mut self,
        conversion: Conversion,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.close_layout_dialog(window, cx);

        let dump = match conversion {
            Conversion::OneGrid => self.dock_dump(cx),
            Conversion::EachGroup => self.solved_dump(cx),
        };
        let Ok(dump) = dump else {
            return;
        };
        let wrapped = match conversion {
            Conversion::OneGrid => crate::panels::canvas::wrap_layout(dump, LAYOUT_VERSION),
            Conversion::EachGroup => {
                let bounds = self.dock.read(cx).bounds();
                let mut area = [f32::from(bounds.size.width), f32::from(bounds.size.height)];

                if area[0] <= 0. || area[1] <= 0. {
                    let size = window.viewport_size();
                    area = [f32::from(size.width), f32::from(size.height)];
                }
                crate::panels::canvas::split_layout(dump, area, LAYOUT_VERSION)
            }
        };
        if !self.apply_layout(wrapped, window, cx) {
            log::warn!("workspace: the converted layout didn't apply");
            return;
        }

        if !settings::design_mode() {
            menubar::toggle_design_mode(cx);
        }

        let Some(canvas) = crate::objects::canvases(self, cx).into_iter().next() else {
            return;
        };
        canvas.update(cx, |canvas, cx| {
            canvas.select(
                Some(crate::panels::canvas::WRAPPED_GRID.to_string()),
                window,
                cx,
            )
        });
    }

    pub fn apply_layout(
        &mut self,
        dump: DockAreaState,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> bool {
        if dump.version != Some(LAYOUT_VERSION)
            || !matches!(dump.center.info, PanelInfo::Stack { .. })
        {
            return false;
        }

        self.stash_active_edits(window, cx);

        register_panels(&self.state, cx.entity().downgrade(), cx);
        let weak_dock = self.dock.downgrade();
        let item = dump.center.to_item(weak_dock.clone(), window, cx);
        let (stack, tabs, bottom) = layout_views(&item);
        self.stack = stack;
        self.center_tabs = tabs.unwrap_or_else(|| tabs_item(Vec::new(), &weak_dock, window, cx).1);
        self.bottom_stack =
            bottom.unwrap_or_else(|| cx.new(|cx| StackPanel::new(Axis::Horizontal, window, cx)));
        self.dock
            .update(cx, |dock, cx| dock.set_center(item, window, cx));
        self.save_layout_soon(window, cx);
        true
    }

    fn apply_empty_layout(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.stash_active_edits(window, cx);
        let weak_dock = self.dock.downgrade();
        let (center, stack, center_tabs, bottom_stack) = empty_layout(&weak_dock, window, cx);
        self.stack = stack;
        self.center_tabs = center_tabs;
        self.bottom_stack = bottom_stack;
        self.dock
            .update(cx, |dock, cx| dock.set_center(center, window, cx));
        self.layout_error = Some(rox_i18n::t!("workspace-workspace-restore-failed"));
        log::warn!("workspace: applied workspace has no restorable layout, starting empty");

        self.set_active_layout(None);
        self.save_layout_soon(window, cx);
    }

    fn set_active_layout(&mut self, name: Option<String>) {
        self.active_layout = name.clone();
        Settings::update(move |s| {
            if let Some(name) = &name {
                s.look.layout_edits.remove(name.as_str());
            }
            s.look.active_layout = name;
        });
    }

    pub(super) fn dock_dump(&self, cx: &App) -> serde_json::Result<serde_json::Value> {
        let mut value = serde_json::to_value(self.dock.read(cx).dump(cx))?;
        denoise_f32(&mut value);
        Ok(value)
    }

    pub(super) fn solved_dump(&self, cx: &App) -> serde_json::Result<serde_json::Value> {
        fn solve(view: &Arc<dyn PanelView>, node: &mut serde_json::Value, cx: &App) {
            let Ok(stack) = view.view().downcast::<StackPanel>() else {
                return;
            };
            let stack = stack.read(cx);
            let panels = stack.panels();
            let sizes = stack.solved_sizes(cx);

            let Some(children) = node.get_mut("children").and_then(|c| c.as_array_mut()) else {
                return;
            };
            if children.len() != panels.len() {
                return;
            }
            for (panel, child) in panels.iter().zip(children.iter_mut()) {
                solve(panel, child, cx);
            }

            if sizes.len() == panels.len()
                && let Some(stack_info) = node.pointer_mut("/info/stack")
            {
                let sizes: Vec<f32> = sizes.into_iter().map(f32::from).collect();
                stack_info["sizes"] = serde_json::json!(sizes);
            }
        }

        let mut value = self.dock_dump(cx)?;
        let root = self.dock.read(cx).items().view();
        if let Some(center) = value.get_mut("center") {
            solve(&root, center, cx);
        }
        Ok(value)
    }

    fn stash_active_edits(&self, window: &Window, cx: &mut Context<Self>) {
        let Some(name) = self.active_layout.clone() else {
            return;
        };
        let Ok(dump) = self.dock_dump(cx) else {
            return;
        };

        let current = window_size(window);
        let maximized = window.is_maximized() || window.is_fullscreen();

        // A maximized window reports no size worth keeping, and the mini's is its own.
        let hands_on = !maximized && !self.on_mini();
        let given = self.given_size;

        Settings::update(move |s| {
            if hands_on {
                layouts::hand_on_size(&mut s.look, &name, given, current);
            }

            let size = layouts::left_size(&s.look, &name, current, maximized);
            s.look.layout_edits.insert(name, LayoutEdit { dump, size });
        });
    }

    pub fn apply_named_layout(
        &mut self,
        name: &str,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> bool {
        self.apply_named_layout_sized(name, false, window, cx)
            .is_some()
    }

    /// Keeps what the window shows and lets its size on the display follow the UI scale.
    pub(super) fn rescale(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let scale = settings::ui_scale();
        if window.scale_boost() == scale {
            return;
        }

        let asked = CutSize::restored(self.cut_size.take(), window_size(window));
        window.set_scale_boost(scale);
        if window.is_maximized() || window.is_fullscreen() {
            return;
        }

        let got = resize_clamped(window, asked, cx);
        let got = LayoutSize {
            width: got.width.into(),
            height: got.height.into(),
            ..Default::default()
        };
        if (got.width, got.height) != (asked.width, asked.height) {
            self.cut_size = Some(CutSize { asked, got });
        }
    }

    /// `mini` is the mini toggle's path. It leaves fullscreen and unmaximises before it gets
    /// here, so it holds the resize only for a macOS fullscreen Space.
    pub(super) fn apply_named_layout_sized(
        &mut self,
        name: &str,
        mini: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Option<Option<gpui::Size<Pixels>>> {
        let settings = Settings::load();
        let preset = layouts::resolve(&settings, name)?;
        let from_mini = self.on_mini();

        let edited = settings.look.layout_edits.get(name).cloned();
        let mut applied = false;
        if let Some(edit) = &edited
            && let Ok(dump) = serde_json::from_value::<DockAreaState>(edit.dump.clone())
        {
            applied = self.apply_layout(dump, window, cx);
        }
        if !applied {
            let dump = serde_json::from_value::<DockAreaState>(preset.dump).ok()?;
            applied = self.apply_layout(dump, window, cx);
        }
        if !applied {
            return None;
        }

        // Leaving the last layout can have handed this one a size, after `settings` was read.
        let size = layouts::arrival_size(&Settings::load().look, name, from_mini);
        self.set_active_layout(Some(name.to_string()));

        let held = match mini {
            true => cfg!(target_os = "macos") && window.is_fullscreen(),
            false => window.is_maximized() || window.is_fullscreen(),
        };

        let mut resized = None;
        if let Some(size) = size
            && !held
            && crate::window_size_override().is_none()
        {
            resized = Some(resize_clamped(window, size, cx));
        }

        self.given_size = (!layouts::carries_size(&settings.look, name)).then(|| match resized {
            Some(size) => LayoutSize {
                width: size.width.into(),
                height: size.height.into(),
                ..Default::default()
            },

            None => window_size(window),
        });

        // gpui stops pumping frames for an idle, unfocused window, so wake it to draw the resize.
        window.activate_window();
        window.refresh();
        Some(resized)
    }

    pub(crate) fn apply_workspace(
        &mut self,
        name: &str,
        shaders: ApplyShaders,
        notice: ShaderNotice,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> bool {
        let Some((bundle, origin)) = crate::workspaces::resolve_with_origin(name) else {
            return false;
        };
        let applied = self.apply_resolved(bundle, origin, shaders, notice, window, cx);
        if applied {
            self.offer_restore("workspace-applied-title", name, window, cx);
        }

        applied
    }

    pub(crate) fn restore_previous_look(
        &mut self,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> bool {
        let Some((bundle, aside)) = crate::workspaces::take_previous() else {
            return false;
        };
        let name = bundle.name.clone();
        let origin = crate::workspaces::Origin::Saved(aside.clone());
        let applied = self.apply_resolved(
            bundle,
            origin,
            ApplyShaders::Wear,
            ShaderNotice::Told,
            window,
            cx,
        );
        let _ = std::fs::remove_file(&aside);

        if applied {
            self.offer_restore("workspace-restored-title", &name, window, cx);
        }
        applied
    }

    /// Only on the front workspace: the live look's dock is the one it holds.
    pub(crate) fn restore_kept_look(
        &mut self,
        path: PathBuf,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        // Read before anything is kept: keeping the current look can prune this very copy.
        let look = match crate::workspaces::read_kept_look(&path) {
            Ok(look) => look,
            Err(e) => {
                log::warn!("look history: restoring {}: {e}", path.display());
                Toast::new(Tone::Bad, e)
                    .title(rox_i18n::t!("workspace-restore-earlier-failed"))
                    .show(window, cx);
                return;
            }
        };

        self.persist(window, cx);
        settings::look_history::keep_now(&settings::look_path());
        Settings::update(move |s| s.look = look);

        let look = Settings::load().look;
        crate::workspaces::show_live_look(&look, None, cx);
        self.reload_live_look(&look, None, window, cx);
    }

    /// Puts back the look from before this launch's refresh of a shipped workspace. Only on the
    /// front workspace, which holds the live look's dock.
    pub(crate) fn undo_shipped_refresh(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.persist(window, cx);
        settings::look_history::keep_now(&settings::look_path());

        if let Err(e) = crate::workspaces::undo_refresh() {
            log::warn!("workspace: undoing the refresh: {e}");
            Toast::new(Tone::Bad, e)
                .title(rox_i18n::t!("workspace-refreshed-undo-failed"))
                .show(window, cx);
            return;
        }

        let look = Settings::load().look;
        crate::workspaces::show_live_look(&look, None, cx);
        self.reload_live_look(&look, None, window, cx);
        apply_post_shader(cx);
    }

    fn apply_resolved(
        &mut self,
        bundle: rox_core::settings::WorkspaceBundle,
        origin: crate::workspaces::Origin,
        shaders: ApplyShaders,
        notice: ShaderNotice,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> bool {
        let name = bundle.name.clone();

        self.persist(window, cx);
        crate::workspaces::keep_previous(&Settings::load());

        if let Err(e) = crate::workspaces::swap_in_files(&bundle, &origin) {
            log::warn!("workspace: applying {name:?}: {e}");
            rox_panel_api::toast::Toast::new(panel::Tone::Bad, e)
                .title(rox_i18n::t!("settings-workspace-apply-failed", name = name))
                .show(window, cx);
            return false;
        }

        // Picks made in the outgoing panels would go on narrowing the incoming ones.
        self.state.query.update(cx, |query, cx| query.clear(cx));

        let bundle = match shaders {
            ApplyShaders::Wear => bundle,
            ApplyShaders::Skip => crate::workspaces::without_shaders(&bundle),
        };

        let prior = Settings::load().post_shader;
        let prior_source = prior
            .enabled
            .then(|| post_shader_source(&prior).ok().flatten())
            .flatten();
        crate::workspaces::apply_look(&bundle, cx);
        // Ahead of the layout, whose own size is measured at the new scale. A layout without one
        // keeps the window as large as it is.
        window.set_scale_boost(settings::ui_scale());

        self.state.signals.set_pool(bundle.signals.clone());
        rox_panel_api::signal_ui::pool_changed(cx);

        let mut pool = bundle.shaders.clone();
        if crate::workspaces::relink_ejected(&bundle.name, &mut pool) {
            settings::set_shader_pool(pool);
        } else {
            settings::note_shader_pool(pool);
        }

        let incoming = bundle.post_shader.clone().unwrap_or_default();
        let persist = incoming.clone();
        Settings::update(move |s| s.post_shader = persist);
        apply_post_shader(cx);

        settings::note_backdrop_shader(bundle.backdrop_shader.clone());

        settings::note_backdrop_renderer(bundle.backdrop_renderer.clone());

        let landed = incoming
            .enabled
            .then(|| post_shader_source(&incoming).ok().flatten())
            .flatten();
        if notice == ShaderNotice::Ask && landed.is_some() && landed != prior_source {
            let player = self.state.player.entity_id();
            crate::settings::shader_confirm::open(
                prior,
                player,
                self.state.now_art.clone(),
                |_| {},
                cx,
            );
        }

        self.active_layout = None;

        self.primary_layout = bundle.primary_layout.clone();
        self.mini_layout = bundle.mini_layout.clone();

        let applied = bundle
            .primary_layout
            .clone()
            .is_some_and(|primary| self.apply_named_layout(&primary, window, cx));
        if !applied {
            self.apply_empty_layout(window, cx);
        }

        // A new look opens to be used, not edited, whatever the window was doing before.
        rox_core::settings::declared::DESIGN_MODE.set(false, cx);

        cx.notify();
        true
    }

    fn offer_restore(
        &mut self,
        title: &'static str,
        name: &str,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if crate::workspaces::previous_name().is_none() {
            return;
        }

        Toast::new(Tone::Good, rox_i18n::t!("workspace-applied-body"))
            .title(rox_i18n::t!(title, name = name))
            .key("workspace-applied")
            .action(
                rox_i18n::t!("workspace-restore-previous"),
                icons::ITERATION_CCW,
                |_, cx| {
                    with_front_workspace(cx, |ws, window, cx| {
                        ws.restore_previous_look(window, cx);
                    })
                },
            )
            .show(window, cx);
    }

    pub(crate) fn reload_live_look(
        &mut self,
        look: &rox_core::settings::LookState,
        was: Option<&rox_core::settings::LookState>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if part_moved(was, look, |look| &look.bundle.signals) {
            self.state.signals.set_pool(look.bundle.signals.clone());
            rox_panel_api::signal_ui::pool_changed(cx);
        }
        self.primary_layout = look.bundle.primary_layout.clone();
        self.mini_layout = look.bundle.mini_layout.clone();

        if part_moved(was, look, |look| &look.layout) {
            self.active_layout = None;

            let dump = look
                .layout
                .clone()
                .and_then(|value| serde_json::from_value::<DockAreaState>(value).ok());
            if !dump.is_some_and(|dump| self.apply_layout(dump, window, cx)) {
                log::warn!("workspace: the edited layout doesn't restore, keeping the dock");
            }
        }

        self.active_layout = look.active_layout.clone();
        cx.notify();
    }

    pub(crate) fn run_layout(
        &mut self,
        name: String,
        target: LayoutTarget,
        cx: &mut Context<Self>,
    ) {
        match target {
            LayoutTarget::NewWindow => crate::open_workspace_with(WorkspaceStart::Preset(name), cx),
            LayoutTarget::Overwrite => {
                self.layout_dialog = Some(LayoutDialog::ConfirmOverwrite(name));
                cx.notify();
            }
            LayoutTarget::Apply => {
                self.layout_dialog = Some(LayoutDialog::ConfirmApply(name));
                cx.notify();
            }
        }
    }

    pub(crate) fn run_workspace(
        &mut self,
        name: String,
        target: WorkspaceTarget,
        cx: &mut Context<Self>,
    ) {
        self.layout_dialog = Some(match target {
            WorkspaceTarget::Overwrite => LayoutDialog::ConfirmOverwriteWorkspace(name),
            WorkspaceTarget::Apply => LayoutDialog::ConfirmApplyWorkspace {
                card: Box::new(crate::workspaces::ApplyCard::for_name(&name)),
                imported: false,
                update: None,
            },
        });
        cx.notify();
    }

    pub(crate) fn save_layout_soon(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        crate::panels::navigation::tabs::refresh(cx);

        self.save_task = Some(cx.spawn_in(window, async move |this, cx| {
            cx.background_executor().timer(SAVE_DEBOUNCE).await;
            this.update_in(cx, |this, window, cx| this.persist(window, cx))
                .ok();
        }));
    }

    pub(crate) fn persist(&mut self, window: &Window, cx: &mut Context<Self>) {
        self.save_task = None;
        let layout = self.dock_dump(cx).ok().filter(|_| !self.dock_is_empty(cx));
        let bounds = window.window_bounds();
        let frame = bounds.get_bounds();
        // X11's frame origin is relative to the WM's decoration, so prefer the platform's read.
        let origin = self
            .placement_origin(window, cx)
            .or_else(|| {
                let saved = (!placement::bounds_have_origin())
                    .then(|| Settings::load().windows.main)
                    .flatten()?;
                Some(WindowOrigin {
                    x: saved.x,
                    y: saved.y,
                })
            })
            .unwrap_or(WindowOrigin {
                x: frame.origin.x.into(),
                y: frame.origin.y.into(),
            });
        let window_state = WindowState {
            x: origin.x,
            y: origin.y,
            width: frame.size.width.into(),
            height: frame.size.height.into(),
            maximized: matches!(bounds, WindowBounds::Maximized(_)),
            pinned: self.pinned(window, cx),
            display: rox_panel_api::windows::display_key(window, cx),
        };

        // A restore still on its way, or one the library couldn't read, keeps the saved session.
        let session =
            (!self.state.player.read(cx).keeps_saved_session()).then(|| self.live_session(cx));
        Settings::update(move |s| {
            if let Some(layout) = layout {
                s.look.layout = Some(layout);
            }
            s.windows.main = Some(window_state);
            if let Some((last_track, last_queue)) = session {
                s.session.last_track = last_track;
                s.session.last_queue = last_queue;
            }
        });
    }

    fn live_session(&self, cx: &App) -> (Option<LastTrack>, Option<QueueState>) {
        let library = self.state.library.read(cx);
        let last_track = self.state.player.read(cx).now_playing().and_then(|now| {
            let id = library.id_for_key(&now.key)?;
            Some(LastTrack {
                id,
                sub: now.key.sub,
                position_secs: now.position_secs,
            })
        });

        let station = self.state.player.read(cx).station().unwrap_or_default();
        let last_queue = self.state.player.read(cx).queue_state().and_then(
            |(entries, cursor, position_secs)| {
                let mut tracks = Vec::with_capacity(entries.len());
                let mut new_cursor = 0;
                for (i, (key, explicit, source, queued_id)) in entries.iter().enumerate() {
                    // A lookup per track is too slow for a queue that holds the whole library.
                    let id = queued_id
                        .filter(|&id| library.has_row(id))
                        .or_else(|| library.id_for_key(key));
                    if let Some(id) = id {
                        if i <= cursor {
                            new_cursor = tracks.len();
                        }
                        let (kind, from_id, name) = source.heard.columns();
                        let from = (!kind.is_empty()).then(|| QueuedFrom {
                            kind: kind.to_string(),
                            id: from_id,
                            name: name.to_string(),
                        });
                        tracks.push(QueuedTrack {
                            id,
                            sub: key.sub,
                            explicit: *explicit,
                            from,
                            origin: source.name.as_ref().map(|name| name.to_string()),
                            refill: source.refill,
                        });
                    }
                }
                (!tracks.is_empty()).then_some(QueueState {
                    entries: tracks,
                    cursor: new_cursor,
                    position_secs,
                    station,
                })
            },
        );

        (last_track, last_queue)
    }
}
