use super::*;

/// Why a window shader isn't drawing, or what stopped a file action on it.
#[derive(Clone, Debug, PartialEq)]
pub(crate) enum WindowShaderError {
    /// The approval gate held the source back, so it never got as far as compiling.
    Unapproved,

    Unread {
        path: PathBuf,
        error: String,
    },

    Eject(String),

    /// Registration turned the program down, for its code, one of its images or the renderer.
    Program(String),
}

impl std::fmt::Display for WindowShaderError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Unapproved => f.write_str(
                "this shader arrived with a workspace and hasn't been approved on this machine",
            ),

            Self::Unread { path, error } => write!(f, "reading {}: {error}", path.display()),

            Self::Eject(error) => write!(f, "ejecting: {error}"),

            Self::Program(error) => f.write_str(error),
        }
    }
}

static POST_SHADER_ERROR: RwLock<Option<WindowShaderError>> = RwLock::new(None);

/// A failed file action on the overlay. It stands until the next one, or until the overlay changes.
static POST_SHADER_NOTE: RwLock<Option<WindowShaderError>> = RwLock::new(None);

pub(crate) fn post_shader_error() -> Option<WindowShaderError> {
    let note = POST_SHADER_NOTE.read().unwrap().clone();

    note.or_else(|| POST_SHADER_ERROR.read().unwrap().clone())
}

pub(crate) fn note_post_shader_action(failed: Option<WindowShaderError>) {
    *POST_SHADER_NOTE.write().unwrap() = failed;
}

static POST_SHADER_GEN: AtomicU64 = AtomicU64::new(0);
static POST_SHADER_APPLIED: RwLock<Option<PostShaderConfig>> = RwLock::new(None);

pub(crate) fn post_shader_gen() -> u64 {
    POST_SHADER_GEN.load(Ordering::Relaxed)
}

pub(crate) fn post_shader_applied() -> Option<PostShaderConfig> {
    POST_SHADER_APPLIED.read().unwrap().clone()
}

static POST_SHADER_ROUTES: RwLock<Vec<Route>> = RwLock::new(Vec::new());

pub(crate) fn set_post_shader_routes(routes: Vec<Route>) {
    *POST_SHADER_ROUTES.write().unwrap() = routes;
}

static POST_SHADER_MANUAL: RwLock<Vec<(u8, f32)>> = RwLock::new(Vec::new());

pub(crate) fn set_post_shader_manual(manual: Vec<(u8, f32)>) {
    *POST_SHADER_MANUAL.write().unwrap() = manual;
}

static POST_SHADER_LABELS: RwLock<Vec<Option<String>>> = RwLock::new(Vec::new());

pub(crate) fn post_shader_slot_labels() -> Vec<Option<String>> {
    POST_SHADER_LABELS.read().unwrap().clone()
}

static POST_SHADER_COVERAGE: AtomicU8 = AtomicU8::new(0);

pub(crate) fn post_shader_overlay() -> Option<bool> {
    match POST_SHADER_COVERAGE.load(Ordering::Relaxed) {
        0 => None,
        code => Some(code == 2),
    }
}

pub(crate) fn toggle_post_shader(cx: &mut App) {
    let on = !Settings::load().post_shader.enabled;
    settings::note_post_shader_on(on);
    Settings::update(move |s| s.post_shader.enabled = on);
    apply_post_shader(cx);
}

#[derive(Default)]
struct ShadedChildren {
    program: Option<(String, panel::shader::ProgramCtx)>,
    windows: Vec<AnyWindowHandle>,
}

impl Global for ShadedChildren {}

#[derive(Default)]
struct PostShaderConfirmWindow(Option<AnyWindowHandle>);

impl Global for PostShaderConfirmWindow {}

pub(crate) fn note_confirm_window(handle: Option<AnyWindowHandle>, cx: &mut App) {
    cx.default_global::<PostShaderConfirmWindow>().0 = handle;
}

/// The pool and inline sources go through the approval gate; a picked file is its own agreement.
pub(crate) fn post_shader_program(
    config: &PostShaderConfig,
) -> Result<Option<(String, panel::shader::ProgramCtx)>, WindowShaderError> {
    use panel::shader::ProgramCtx;

    let gated = |source: String| match panel::shader::approved(&source) {
        true => Ok((!source.trim().is_empty()).then_some(source)),
        false => Err(WindowShaderError::Unapproved),
    };
    if let Some(name) = config.name.as_deref() {
        return match settings::shader_pool_get(name) {
            Some(entry) => Ok(gated(entry.source)?.map(|s| (s, ProgramCtx::named(name)))),
            None => Ok(None),
        };
    }
    if !config.source.trim().is_empty() {
        return Ok(gated(config.source.clone())?.map(|s| (s, ProgramCtx::detached())));
    }
    let Some(path) = config.path.as_ref() else {
        return Ok(None);
    };
    std::fs::read_to_string(path)
        .map(|source| Some((source, ProgramCtx::file(path))))
        .map_err(|e| WindowShaderError::Unread {
            path: path.clone(),
            error: e.to_string(),
        })
}

pub(crate) fn post_shader_source(
    config: &PostShaderConfig,
) -> Result<Option<String>, WindowShaderError> {
    Ok(post_shader_program(config)?.map(|(source, _)| source))
}

/// Every backdrop paint writes this one, so a failed file action has its own beside it.
static BACKDROP_SHADER_ERROR: RwLock<Option<WindowShaderError>> = RwLock::new(None);

static BACKDROP_SHADER_NOTE: RwLock<Option<WindowShaderError>> = RwLock::new(None);

pub(crate) fn backdrop_shader_error() -> Option<WindowShaderError> {
    let note = BACKDROP_SHADER_NOTE.read().unwrap().clone();
    if note.is_some() {
        return note;
    }

    // A backdrop the gate holds back never paints, so the paint can't note it.
    let held = settings::backdrop_shader()
        .filter(|config| config.enabled)
        .and_then(|config| panel::shader::resolve_source(config.name.as_deref(), &config.source))
        .is_some_and(|source| !panel::shader::approved(&source));
    if held {
        return Some(WindowShaderError::Unapproved);
    }

    BACKDROP_SHADER_ERROR.read().unwrap().clone()
}

pub(crate) fn note_backdrop_shader_action(failed: Option<WindowShaderError>) {
    *BACKDROP_SHADER_NOTE.write().unwrap() = failed;
}

pub(crate) fn refresh_backdrop(cx: &mut App) {
    cx.refresh_windows();
}

pub(crate) fn backdrop_shader_config() -> PostShaderConfig {
    settings::backdrop_shader().unwrap_or_else(|| PostShaderConfig {
        all_windows: true,
        ..Default::default()
    })
}

pub(crate) fn write_backdrop_shader(config: PostShaderConfig, cx: &mut App) {
    let config = (config.configured() || !config.routes.is_empty() || !config.manual.is_empty())
        .then_some(config);
    note_backdrop_shader_action(None);

    let was = settings::backdrop_shader();
    settings::note_backdrop_shader(config.clone());
    Settings::update(move |s| {
        settings::lay_changes(&mut s.look.bundle.backdrop_shader, &was, &config)
    });
    refresh_backdrop(cx);
}

pub(crate) fn install_backdrop_shade() {
    rox_services::backdrop::set_shade(|window, cx| {
        let visual = crate::backdrop_visual::layer(window, backdrop_allowed(window, cx));
        let renderer = crate::backdrop_renderer::layer(window, visual.is_some(), cx);
        let shader = settings::backdrop_shader()
            .filter(|config| config.enabled)
            .filter(|config| config.all_windows || workspace_window(window, cx))
            .and_then(|_| backdrop_shader_layer());
        if visual.is_none() && renderer.is_none() && shader.is_none() {
            return None;
        }
        Some(
            div()
                .absolute()
                .inset_0()
                .children(visual)
                .children(renderer)
                .children(shader)
                .into_any_element(),
        )
    });

    rox_services::backdrop::set_gate(backdrop_allowed);
}

fn backdrop_allowed(window: &Window, cx: &App) -> bool {
    rox_design::palette::backdrop_all_windows() || workspace_window(window, cx)
}

pub(crate) fn set_backdrop_all_windows(on: bool, cx: &mut App) {
    rox_design::palette::set_backdrop_all_windows(on, cx);
    Settings::update(move |s| s.look.bundle.appearance.backdrop_all_windows = on);
    // The palette repaints by handle, which misses a window mid-update.
    cx.refresh_windows();
}

fn workspace_window(window: &Window, cx: &App) -> bool {
    let id = window.window_handle().window_id();
    cx.try_global::<WorkspaceWindows>()
        .is_some_and(|windows| windows.open.iter().any(|w| w.handle.window_id() == id))
}

fn backdrop_surface() -> Option<panel::shader::PanelSurface> {
    let config = settings::backdrop_shader()?;
    if !config.enabled {
        return None;
    }
    let chrome = panel::PanelChrome {
        shader: Some(panel::PanelShader {
            enabled: config.enabled,
            source: config.source,
            name: config.name,
            path: config.path,
            routes: config.routes,
            manual: config.manual,
            run_when_idle: config.run_when_idle,
        }),
        ..Default::default()
    };
    panel::shader::PanelSurface::build(&chrome, rox_design::palette::Sides::default())
}

fn backdrop_shader_layer() -> Option<AnyElement> {
    let surface = backdrop_surface()?;
    Some(
        div()
            .absolute()
            .inset_0()
            .child(
                canvas(
                    |_, _, _| {},
                    move |bounds, _, window, cx| {
                        surface.paint(bounds, window, cx);

                        *BACKDROP_SHADER_ERROR.write().unwrap() =
                            panel::shader::error(window.current_view())
                                .map(WindowShaderError::Program);
                    },
                )
                .size_full(),
            )
            .into_any_element(),
    )
}

fn post_shader_watch(config: &PostShaderConfig) -> Option<PathBuf> {
    if config.name.is_some() || !config.source.trim().is_empty() {
        return None;
    }
    config.path.clone()
}

pub(crate) fn apply_post_shader(cx: &mut App) {
    note_post_shader_action(None);

    cx.defer(|cx| {
        let config = Settings::load().post_shader;
        settings::note_post_shader_on(config.enabled);

        *POST_SHADER_APPLIED.write().unwrap() = Some(config.clone());
        POST_SHADER_GEN.fetch_add(1, Ordering::Relaxed);
        let open: Vec<(AnyWindowHandle, Entity<Workspace>)> = cx
            .default_global::<WorkspaceWindows>()
            .open
            .iter()
            .filter_map(|w| Some((w.handle, typed_workspace(&w.workspace)?)))
            .collect();
        for (handle, workspace) in open {
            handle
                .update(cx, |_, window, cx| {
                    workspace.update(cx, |workspace, cx| workspace.apply_post_shader(window, cx));
                })
                .ok();
        }

        let program = (config.enabled && config.all_windows)
            .then(|| post_shader_program(&config).ok().flatten())
            .flatten();
        let previous = std::mem::take(&mut cx.default_global::<ShadedChildren>().windows);
        let shading = program.is_some();
        cx.default_global::<ShadedChildren>().program = program;
        if shading {
            sweep_shaded_children(cx);
        } else {
            for handle in previous {
                handle
                    .update(cx, |_, window, _| {
                        window.set_post_shader(None);
                    })
                    .ok();
            }
        }

        cx.refresh_windows();
    });
}

fn sweep_shaded_children(cx: &mut App) {
    let Some((source, ctx)) = cx.default_global::<ShadedChildren>().program.clone() else {
        return;
    };
    let workspaces: Vec<AnyWindowHandle> = cx
        .default_global::<WorkspaceWindows>()
        .open
        .iter()
        .map(|w| w.handle)
        .collect();
    let confirm = cx.default_global::<PostShaderConfirmWindow>().0;
    let shaded = cx.default_global::<ShadedChildren>().windows.clone();

    let cover_from = panel::shader::uses_cover(&source)
        .then(|| {
            cx.default_global::<WorkspaceWindows>()
                .open
                .iter()
                .min_by_key(|w| w.opened)
                .map(|w| w.handle.window_id().as_u64())
        })
        .flatten();
    for handle in cx.windows() {
        if workspaces.contains(&handle)
            || Some(handle) == confirm
            || shaded.contains(&handle)
            || rox_panel_api::share::mirror_window(handle.window_id())
        {
            continue;
        }
        let installed = handle
            .update(cx, |_, window, _| {
                if let Some(primary) = cover_from {
                    panel::shader::adopt_cover(
                        primary,
                        window.window_handle().window_id().as_u64(),
                    );
                }

                match panel::shader::register_program(window, &source, &ctx) {
                    Ok(id) => {
                        window.set_post_shader(Some(id));
                        true
                    }
                    Err(_) => false,
                }
            })
            .unwrap_or(false);
        if installed {
            cx.default_global::<ShadedChildren>().windows.push(handle);
        }
    }
}

/// Wakes by notifying the child's root view: a `refresh` rebuilds every view uncached,
/// which at frame cadence saturated the main thread.
fn push_child_signals(signals: [f32; 16], meta: [f32; 8], cx: &mut App) {
    let shaded = cx.default_global::<ShadedChildren>().windows.clone();
    for handle in shaded {
        let alive = handle
            .update(cx, |root, window, cx| {
                let mut meta = meta;
                meta[6] = panel::shader::cursor_presence(window);
                window.set_post_signals(signals, meta);
                cx.notify(root.entity_id());
            })
            .is_ok();
        if !alive {
            cx.default_global::<ShadedChildren>()
                .windows
                .retain(|h| *h != handle);
        }
    }
}

fn push_child_mouse(cx: &mut App) {
    let shaded = cx.default_global::<ShadedChildren>().windows.clone();
    for handle in shaded {
        let alive = handle
            .update(cx, |root, window, cx| {
                window.set_post_mouse();
                cx.notify(root.entity_id());
            })
            .is_ok();
        if !alive {
            cx.default_global::<ShadedChildren>()
                .windows
                .retain(|h| *h != handle);
        }
    }
}

fn post_shader_signals(hub: &SignalHub) -> [f32; panel::shader::SLOTS] {
    let manual = POST_SHADER_MANUAL.read().unwrap().clone();
    let mut targets = panel::shader::SlotTargets::default();
    for (slot, value) in &manual {
        if let Some(entry) = targets.slots.get_mut(*slot as usize) {
            *entry = *value;
        }
    }
    let routes = POST_SHADER_ROUTES.read().unwrap();
    if routes.is_empty() {
        for (slot, signal) in hub.pool().iter().take(targets.slots.len()).enumerate() {
            if manual.iter().any(|(at, _)| *at as usize == slot) {
                continue;
            }
            targets.slots[slot] = hub.value(signal.id).unwrap_or(0.0);
        }
        return targets.slots;
    }
    rox_panel_api::signal_ui::apply_routes(&routes, hub, &mut targets);
    targets.slots
}

pub(super) struct PostShaderDriver {
    path: Option<PathBuf>,
    stamp: Option<(u64, i64)>,
    checked: Instant,
    pub(super) active: bool,
    was_live: bool,
    meta: [f32; 8],
    run_when_idle: bool,
    uses_cover: bool,
    pub(super) reads_cursor: bool,
    cover: u64,
    pace: rox_panel_api::pace::Pace,
}

impl Workspace {
    pub(super) fn apply_post_shader(&mut self, window: &mut Window, cx: &App) {
        let config = Settings::load().post_shader;

        settings::note_post_shader_on(config.enabled);
        set_post_shader_routes(config.routes.clone());
        set_post_shader_manual(config.manual.clone());
        if !config.enabled {
            self.clear_post_shader(window);

            *POST_SHADER_LABELS.write().unwrap() = post_shader_source(&config)
                .ok()
                .flatten()
                .map(|source| panel::shader::slot_labels(&source))
                .unwrap_or_default();
            return;
        }
        let mut driver = PostShaderDriver {
            path: post_shader_watch(&config),
            stamp: None,
            checked: Instant::now(),
            active: self
                .post_shader
                .as_ref()
                .is_some_and(|driver| driver.active),
            was_live: true,
            meta: [0.0; 8],
            run_when_idle: config.run_when_idle,
            uses_cover: false,
            reads_cursor: false,
            cover: 0,
            pace: Default::default(),
        };
        driver.stamp = driver.path.as_deref().and_then(settings::file_stamp);
        let (source, ctx) = match post_shader_program(&config) {
            Ok(Some(program)) => program,
            Ok(None) => {
                self.clear_post_shader(window);
                return;
            }

            Err(error) => {
                log::warn!("post shader: {error}");
                *POST_SHADER_ERROR.write().unwrap() = Some(error);
                self.post_shader = Some(driver);
                return;
            }
        };

        *POST_SHADER_LABELS.write().unwrap() = panel::shader::slot_labels(&source);
        POST_SHADER_COVERAGE.store(
            if panel::shader::overlay(&source) {
                2
            } else {
                1
            },
            Ordering::Relaxed,
        );

        driver.uses_cover = panel::shader::uses_cover(&source);
        if driver.uses_cover {
            driver.cover = panel::shader::poll_cover(window, cx);
        }
        driver.reads_cursor = panel::shader::reads_cursor(&source);

        match panel::shader::register_program(window, &source, &ctx) {
            Ok(id) => {
                window.set_post_shader(Some(id));
                driver.active = true;
                *POST_SHADER_ERROR.write().unwrap() = None;
            }
            Err(error) => {
                log::warn!("post shader: {error}");
                *POST_SHADER_ERROR.write().unwrap() = Some(WindowShaderError::Program(error));
            }
        }
        self.post_shader = Some(driver);
    }

    fn clear_post_shader(&mut self, window: &mut Window) {
        if self.post_shader.take().is_some_and(|driver| driver.active) {
            window.set_post_shader(None);
        }
        *POST_SHADER_ERROR.write().unwrap() = None;
        *POST_SHADER_LABELS.write().unwrap() = Vec::new();
        POST_SHADER_COVERAGE.store(0, Ordering::Relaxed);
    }

    pub(super) fn drive_post_shader(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(driver) = &mut self.post_shader else {
            return;
        };

        let primary = cx
            .default_global::<WorkspaceWindows>()
            .open
            .iter()
            .min_by_key(|w| w.opened)
            .is_some_and(|w| w.handle == window.window_handle());
        if driver.checked.elapsed().as_secs_f32() > 1.0 {
            driver.checked = Instant::now();

            let moved = driver
                .path
                .as_deref()
                .is_some_and(|path| settings::file_stamp(path) != driver.stamp);
            if moved {
                apply_post_shader(cx);
            } else if primary {
                cx.defer(sweep_shaded_children);
            }
        }

        if self
            .post_shader
            .as_ref()
            .is_some_and(|driver| driver.uses_cover)
        {
            let rev = panel::shader::poll_cover(window, cx);
            if self
                .post_shader
                .as_ref()
                .is_some_and(|driver| driver.cover != rev)
            {
                self.apply_post_shader(window, cx);
                if primary {
                    cx.defer(|cx| {
                        cx.default_global::<ShadedChildren>().windows.clear();
                        sweep_shaded_children(cx);
                    });
                }
            }
        }
        if !self
            .post_shader
            .as_ref()
            .is_some_and(|driver| driver.active)
        {
            return;
        }
        let run_when_idle = self
            .post_shader
            .as_ref()
            .is_some_and(|driver| driver.run_when_idle);
        let hub = self.state.signals.clone();

        let live = hub.live();

        let settling = !live && hub.settling();
        let was_live = std::mem::replace(
            &mut self.post_shader.as_mut().expect("checked above").was_live,
            live,
        );
        let signals = post_shader_signals(&hub);
        let meta = panel::shader::meta_slots(window, cx);

        let cursor_live = self
            .post_shader
            .as_ref()
            .is_some_and(|driver| driver.reads_cursor)
            && meta[6] > 0.0;

        let stale_meta = self
            .post_shader
            .as_ref()
            .is_some_and(|driver| driver.meta != meta);

        if !live && !was_live && !settling && !stale_meta {
            if run_when_idle || cursor_live {
                window.set_post_mouse();
                self.next_post_frame(window, cx);
                if primary {
                    cx.defer(push_child_mouse);
                }
            }
            return;
        }
        if let Some(driver) = self.post_shader.as_mut() {
            driver.meta = meta;
        }
        window.set_post_signals(signals, meta);
        if live || settling || run_when_idle || cursor_live {
            self.next_post_frame(window, cx);
        }
        if primary {
            cx.defer(move |cx| push_child_signals(signals, meta, cx));
        }
    }

    fn next_post_frame(&mut self, window: &mut Window, cx: &mut App) {
        let fps = rox_panel_api::pace::fps(None);
        match self.post_shader.as_mut() {
            Some(driver) => driver.pace.next_frame(fps, window, cx),
            None => window.request_animation_frame(),
        }
    }
}

#[cfg(test)]
mod shader_feed_tests {
    use super::*;
    use rox_viz::AudioFeed;
    use rox_viz::signal::Source;

    fn silent_hub() -> (SignalHub, u64) {
        let hub = SignalHub::with_feed(Vec::new(), Arc::new(AudioFeed::new()));
        let (id, _) = hub.add(
            Source::Band {
                lo: 30.0,
                hi: 120.0,
            },
            0.0,
        );

        assert!(
            hub.value(id).is_some(),
            "the first read should give the band a slot"
        );
        (hub, id)
    }

    #[test]
    fn routes_take_over_the_feed_and_nothing_routed_keeps_pool_order() {
        let (hub, id) = silent_hub();
        set_post_shader_routes(Vec::new());
        assert_eq!(post_shader_signals(&hub), [0.0; panel::shader::SLOTS]);

        set_post_shader_routes(vec![Route {
            enabled: true,
            signal: id,
            target: panel::shader::slot_target(3),
            from: 0.5,
            to: 1.0,
            ..Route::default()
        }]);
        let signals = post_shader_signals(&hub);

        assert!(
            (signals[3] - 0.5).abs() < 1e-4,
            "slot 3 should read the route's quiet end, got {}",
            signals[3]
        );

        assert_eq!(signals[0], 0.0);

        set_post_shader_routes(vec![Route {
            enabled: true,
            signal: id + 99,
            target: panel::shader::slot_target(1),
            from: 0.5,
            to: 1.0,
            ..Route::default()
        }]);
        assert_eq!(post_shader_signals(&hub), [0.0; panel::shader::SLOTS]);

        set_post_shader_manual(vec![(5, 0.75), (3, 0.2)]);
        set_post_shader_routes(vec![Route {
            enabled: true,
            signal: id,
            target: panel::shader::slot_target(3),
            from: 0.5,
            to: 1.0,
            ..Route::default()
        }]);
        let signals = post_shader_signals(&hub);
        assert!(
            (signals[5] - 0.75).abs() < 1e-4,
            "an unrouted hand-set slot reads its value, got {}",
            signals[5]
        );
        assert!(
            (signals[3] - 0.5).abs() < 1e-4,
            "the route wins over the hand-set value, got {}",
            signals[3]
        );

        set_post_shader_routes(Vec::new());
        set_post_shader_manual(vec![(0, 0.9)]);
        let signals = post_shader_signals(&hub);
        assert!(
            (signals[0] - 0.9).abs() < 1e-4,
            "the pool feed steps around a hand-set slot, got {}",
            signals[0]
        );
        set_post_shader_manual(Vec::new());
        set_post_shader_routes(Vec::new());
    }
}

#[cfg(test)]
mod post_shader_program_tests {
    use super::*;
    use panel::shader::ProgramCtx;

    const SOURCE: &str = "fn fs_user(uv: vec2<f32>) -> vec4<f32> { return vec4<f32>(1.0); }";

    #[test]
    fn the_post_program_carries_where_its_source_came_from() {
        settings::note_approved(&panel::shader::fingerprint(SOURCE));

        let inline = PostShaderConfig {
            source: SOURCE.to_string(),
            ..PostShaderConfig::default()
        };
        assert_eq!(
            post_shader_program(&inline).expect("inline resolves"),
            Some((SOURCE.to_string(), ProgramCtx::detached()))
        );

        settings::note_shader_pool(vec![settings::NamedShader {
            name: "Grain".to_string(),
            source: SOURCE.to_string(),
            path: None,
            assets: Vec::new(),
        }]);
        let named = PostShaderConfig {
            name: Some("Grain".to_string()),
            source: "// the config's own".to_string(),
            ..PostShaderConfig::default()
        };
        assert_eq!(
            post_shader_program(&named).expect("the pool resolves"),
            Some((SOURCE.to_string(), ProgramCtx::named("Grain")))
        );

        settings::note_shader_pool(Vec::new());
        assert_eq!(
            post_shader_program(&named).expect("a miss isn't an error"),
            None
        );

        let tmp = tempfile::tempdir().unwrap();
        let dir = tmp.path().join("rox-post-shader-origin");
        std::fs::create_dir_all(&dir).expect("scratch dir");
        let path = dir.join("post.wgsl");
        std::fs::write(&path, SOURCE).expect("write");
        let file = PostShaderConfig {
            path: Some(path.clone()),
            ..PostShaderConfig::default()
        };
        assert_eq!(
            post_shader_program(&file).expect("the file resolves"),
            Some((SOURCE.to_string(), ProgramCtx::file(&path)))
        );
        std::fs::remove_dir_all(&dir).ok();

        assert!(
            matches!(
                post_shader_program(&file),
                Err(WindowShaderError::Unread { path: gone, .. }) if gone == path
            ),
            "a file that's gone says so"
        );

        settings::forget_approved(&panel::shader::fingerprint(SOURCE));
    }
}
