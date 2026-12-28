use super::*;

use gpui::{Corner, MouseDownEvent, MouseMoveEvent, Point, Stateful, anchored, point};
use gpui_component::Sizable as _;
use gpui_component::scroll::Scrollbar;
use rox_core::settings::MenubarButtons;
use rox_core::settings::declared;
use rox_core::settings::panel_presets::PresetEntry;
use rox_panel_kit::bar_control;

pub(crate) type NavSlot = (usize, Option<usize>);

pub(crate) enum NavRun {
    Action(MenuAction),
    Layout(String, LayoutTarget),
    Workspace(String, WorkspaceTarget),
    Preset(SaveScope, String, PanelTarget),
    PluginPanel(String, String, PanelTarget),
    RendererPanel(String, PanelTarget),
    PanelWindow(&'static PanelDef),
    SaveLayout,
    SaveWorkspace,
    KeptLook(PathBuf),
}

pub(crate) enum NavRow {
    Run(NavRun),
    Open(usize),
}

const ISSUES_URL: &str = rox_core::repo_url!("/issues/new/choose");
const CHAT_URL: &str = "https://hivecom.net/chat?channel=rox";
const DISCORD_URL: &str = "https://discord.gg/QAynRTUHG5";

const MENU_MARGIN: Pixels = px(8.);

impl Workspace {
    pub(crate) fn run(&mut self, action: MenuAction, window: &mut Window, cx: &mut Context<Self>) {
        match action {
            MenuAction::NewWindow => crate::open_workspace(cx),
            MenuAction::EmptyWindow => {
                crate::open_workspace_with(WorkspaceStart::Empty, cx);

                // An empty window has nothing to click until design mode shows its buttons.
                declared::DESIGN_MODE.set(true, cx);
            }
            MenuAction::TogglePlayback => {
                self.state
                    .player
                    .update(cx, |player, _| player.toggle_pause());
            }
            MenuAction::Stop => {
                self.state.player.update(cx, |player, cx| player.stop(cx));
            }
            MenuAction::AbRepeat => {
                self.state
                    .player
                    .update(cx, |player, cx| player.ab_mark(cx));
            }
            MenuAction::GoToTime => self.toggle_goto(window, cx),
            MenuAction::Sleep(pick) => {
                let after = pick.minutes().map(|m| Duration::from_secs(m * 60));
                self.state
                    .player
                    .update(cx, |player, cx| player.set_sleep(after, cx));
            }
            MenuAction::Speed(percent) => {
                let speed = f32::from(percent) / 100.;
                self.state
                    .player
                    .update(cx, |player, cx| player.set_speed(speed, cx));
            }
            MenuAction::Pitch(semitones) => {
                if let Some(semitones) = rox_panel_api::buttons::pitch_arg(semitones) {
                    self.state
                        .player
                        .update(cx, |player, cx| player.set_pitch(semitones, cx));
                }
            }
            MenuAction::ToggleKeepPitch => {
                self.state.player.update(cx, |player, cx| {
                    let on = !player.keep_pitch();
                    player.set_keep_pitch(on, cx);
                });
            }
            MenuAction::Next => {
                self.state.player.update(cx, |player, cx| player.next(cx));
            }
            MenuAction::Previous => {
                self.state.player.update(cx, |player, cx| player.prev(cx));
            }
            MenuAction::OpenSettings => crate::settings::window::open(
                self.state.clone(),
                cx.entity().downgrade(),
                window.window_handle(),
                self.dock.clone(),
                cx,
            ),
            MenuAction::OpenPanel(def) => {
                let panel = (def.build)(&self.state, cx.entity().downgrade(), window, cx);
                match def.placement {
                    PanelPlacement::Center => self.add_center(panel, window, cx),
                    PanelPlacement::Bottom => self.add_bottom(panel, window, cx),
                    PanelPlacement::Top => self.add_top(panel, window, cx),
                }
            }
            MenuAction::OpenStats => crate::stats_window::open(self.state.clone(), cx),
            MenuAction::OpenRecap => crate::stats_window::open_recap(self.state.clone(), cx),
            MenuAction::OpenHealth => crate::health_window::open(self.state.clone(), cx),
            MenuAction::OpenPowerSearch => crate::search_window::open(self.state.clone(), cx),
            MenuAction::OpenQuickPlay => self.toggle_quick_play(window, cx),
            MenuAction::OpenCommandPalette => self.toggle_palette(window, cx),
            MenuAction::OpenConsole => crate::console_window::open(cx),
            MenuAction::OpenTasks => crate::tasks_window::open(cx),
            MenuAction::OpenAddons => crate::addons_window::open(cx),
            MenuAction::BrowseWorkspaces => {
                crate::workspaces_window::open(self.state.clone(), cx);
            }
            MenuAction::OpenEqualizer => crate::eq_window::open(cx),
            MenuAction::RescanLibrary => self.rescan_library(cx),
            MenuAction::MeasureReplayGain => {
                self.start_pass_prompt(crate::pass_prompt::Pass::ReplayGain, cx)
            }
            MenuAction::AnalyzeTempo => self.start_pass_prompt(
                crate::pass_prompt::Pass::Tempo {
                    retry_refused: false,
                },
                cx,
            ),
            MenuAction::BuildAcoustic => {
                self.start_pass_prompt(crate::pass_prompt::Pass::Acoustic, cx)
            }
            MenuAction::FillSortNames => self.start_pass_prompt(
                crate::pass_prompt::Pass::SortNames {
                    scope: crate::sortnames_job::Scope::default(),
                },
                cx,
            ),
            MenuAction::RomanizeLibrary => {
                self.start_pass_prompt(crate::pass_prompt::Pass::Romanize, cx)
            }
            MenuAction::DownloadLyrics => {
                self.start_pass_prompt(crate::pass_prompt::Pass::Lyrics, cx)
            }
            MenuAction::FindDuplicates => self.open_duplicates(cx),
            MenuAction::TagGenres => self.open_genre_tagger(cx),
            MenuAction::OpenSignals => crate::signals_window::open(cx),
            MenuAction::OpenComposition => crate::composition_window::open(
                self.state.clone(),
                cx.entity().downgrade(),
                window.window_handle(),
                self.dock.clone(),
                cx,
            ),
            MenuAction::OpenWelcome => crate::startup::welcome_window::open(self.state.clone(), cx),
            MenuAction::OpenAbout => crate::startup::about_window::open(self.state.clone(), cx),
            MenuAction::ReportIssue => {
                rox_core::desktop::open_url(cx, "menubar: report issue", ISSUES_URL)
            }
            MenuAction::OpenChat => rox_core::desktop::open_url(cx, "menubar: open chat", CHAT_URL),
            MenuAction::OpenDiscord => {
                rox_core::desktop::open_url(cx, "menubar: open discord", DISCORD_URL)
            }
            MenuAction::ToggleMenubar => {
                declared::HIDE_MENUBAR.set(!settings::hide_menubar(), cx);
            }

            MenuAction::PickColor => rox_panel_api::picker::pick(window, cx),
            MenuAction::ToggleDesignMode => {
                self.close_menus(cx);
                toggle_design_mode(cx);
            }
            MenuAction::ToggleDecorations => {
                declared::OS_DECORATIONS.set(!settings::os_decorations(), cx);
            }
            MenuAction::ToggleArtTheming => {
                declared::ART_THEMING.set(!palette::art_theming(), cx);
            }
            MenuAction::ToggleArtTint => {
                let next = match palette::art_tint() {
                    palette::ArtTint::Palette => palette::ArtTint::Surfaces,
                    palette::ArtTint::Surfaces => palette::ArtTint::Palette,
                };
                declared::ART_TINT.set(next, cx);
            }
            MenuAction::TogglePostShader => {
                crate::workspace::toggle_post_shader(cx);
                native_menu::rebuild(cx);
            }
            MenuAction::ImportWorkspace => self.import_workspace(window, cx),
            MenuAction::ExportWorkspace => self.export_workspace(window, cx),
            MenuAction::ConvertLayoutToCanvas => self.convert_layout_to_canvas(window, cx),
            MenuAction::ToggleQuitToTray => {
                declared::QUIT_TO_TRAY.set(!settings::quit_to_tray(), cx);
            }
            MenuAction::CloseWindow => {
                // Deferred: the teardown reads every panel, which panics inside its own update.
                let ws = cx.entity();
                window.defer(cx, move |window, cx| {
                    if is_workspace_window(window, cx) {
                        close_workspace_window(Some(ws), window, cx);
                    }
                    window.remove_window();
                });
            }
            MenuAction::Quit => cx.quit(),
        }
    }

    pub(crate) fn note_modifiers(&mut self, modifiers: Modifiers, cx: &mut Context<Self>) {
        if rox_panel_api::picker::takes_modifiers(modifiers, cx) {
            self.cancel_alt_tap();
            return;
        }

        let tap = self
            .alt_tap
            .note(modifiers, Instant::now(), self.pointer_down);
        if tap == AltTapKind::None {
            return;
        }
        if !settings::hide_menubar() {
            self.set_menu_keys(!self.menubar_keys, cx);
            return;
        }
        if tap == AltTapKind::DoubleTap {
            self.menubar_pinned = !self.menubar_pinned;
            self.menubar_touched = false;
            self.set_menu_keys(self.menubar_pinned, cx);
            cx.notify();
        }
    }

    fn set_menu_keys(&mut self, on: bool, cx: &mut Context<Self>) {
        let on = on && !cfg!(target_os = "macos");
        if self.menubar_keys == on {
            return;
        }
        self.menubar_keys = on;
        if on {
            self.menu_top = self.open_menu.unwrap_or(0);
            if self.menubar_collapsed {
                self.menu_root = true;
            }
        } else {
            self.close_menus(cx);
        }
        cx.notify();
    }

    pub(crate) fn drop_menu_keys(&mut self, cx: &mut Context<Self>) -> bool {
        if !self.menubar_keys {
            return false;
        }
        self.set_menu_keys(false, cx);
        true
    }

    pub(crate) fn cancel_alt_tap(&mut self) {
        self.alt_tap.cancel();
    }

    pub(crate) fn unpin_menubar(&mut self, cx: &mut Context<Self>) -> bool {
        if !self.menubar_pinned {
            return false;
        }
        self.menubar_pinned = false;
        self.menubar_touched = false;
        self.set_menu_keys(false, cx);
        cx.notify();
        true
    }

    pub(crate) fn menu_key(
        &mut self,
        event: &KeyDownEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> bool {
        if !self.menubar_keys {
            return false;
        }
        let modifiers = event.keystroke.modifiers;

        if modifiers.control || modifiers.alt || modifiers.platform || modifiers.function {
            return false;
        }
        // The keys drop a row the pointer had waiting.
        self.clear_menu_aims();
        match event.keystroke.key.as_str() {
            "escape" => self.menu_escape(cx),
            "up" => self.menu_step(-1, cx),
            "down" => self.menu_step(1, cx),
            "left" => self.menu_out(cx),
            "right" => self.menu_in(cx),
            "enter" | "space" => self.menu_enter(window, cx),
            key => {
                if let Some(index) = mnemonic_menu(key) {
                    self.open_top(index, cx);
                }
            }
        }

        true
    }

    fn menu_escape(&mut self, cx: &mut Context<Self>) {
        if self.open_subgroup.is_some() {
            self.open_subgroup = None;
            self.menu_group_slot = None;
            cx.notify();
        } else if self.open_submenu.is_some() {
            self.open_flyout(None);
            cx.notify();
        } else if self.open_menu.is_some() && self.menu_root {
            self.show_top(None);
            cx.notify();
        } else if self.open_menu.is_some() {
            self.close_menus(cx);
        } else {
            self.set_menu_keys(false, cx);
            self.unpin_menubar(cx);
        }
    }

    fn menu_step(&mut self, delta: isize, cx: &mut Context<Self>) {
        if self.open_menu.is_none() && self.menu_root {
            self.menu_top = self.step_top(delta);
            cx.notify();
            return;
        }
        if self.open_menu.is_none() {
            self.open_top(self.menu_top, cx);
            if delta < 0 {
                self.menu_slot = self.menu_rows().last().map(|(slot, _)| *slot);
                self.menu_scroll_follow();
                cx.notify();
            }
            return;
        }
        if self.open_subgroup.is_some() {
            self.menu_group_slot = step_index(self.menu_group_slot, delta, self.group_rows().len());
        } else if self.open_submenu.is_some() {
            self.menu_sub_slot = step_index(self.menu_sub_slot, delta, self.flyout_rows().len());
        } else {
            let rows = self.menu_rows();
            let at = self
                .menu_slot
                .and_then(|slot| rows.iter().position(|(row, _)| *row == slot));
            self.menu_slot = step_index(at, delta, rows.len()).map(|i| rows[i].0);
        }
        self.menu_scroll_follow();
        cx.notify();
    }

    fn menu_out(&mut self, cx: &mut Context<Self>) {
        if self.open_subgroup.is_some() {
            self.open_subgroup = None;
            self.menu_group_slot = None;
        } else if self.open_submenu.is_some() {
            self.open_flyout(None);
        } else if self.menu_root {
            self.show_top(None);
        } else if self.open_menu.is_some() {
            self.open_top(self.step_top(-1), cx);
            return;
        } else {
            self.menu_top = self.step_top(-1);
        }
        cx.notify();
    }

    fn menu_in(&mut self, cx: &mut Context<Self>) {
        if self.open_subgroup.is_some() {
            return;
        }
        if self.open_submenu.is_some() {
            if let Some(NavRow::Open(group)) = self.row_at(self.flyout_rows(), self.menu_sub_slot) {
                self.open_subgroup = Some(group);
                self.reset_menu_scrolls(self.level(2));
                self.menu_group_slot = (!self.group_rows().is_empty()).then_some(0);
                self.menu_scroll_follow();
                cx.notify();
            }
            return;
        }
        if self.open_menu.is_some() {
            if let Some(NavRow::Open(entry)) = self.current_row() {
                self.open_flyout(Some(entry));
                self.menu_sub_slot = (!self.flyout_rows().is_empty()).then_some(0);
                self.menu_scroll_follow();
                cx.notify();
            } else if !self.menu_root {
                self.open_top(self.step_top(1), cx);
            }
            return;
        }
        if self.menu_root {
            self.open_top(self.menu_top, cx);
            return;
        }
        self.menu_top = self.step_top(1);
        cx.notify();
    }

    fn menu_enter(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.open_menu.is_none() {
            self.open_top(self.menu_top, cx);
            return;
        }
        let row = if self.open_subgroup.is_some() {
            self.row_at(self.group_rows(), self.menu_group_slot)
        } else if self.open_submenu.is_some() {
            self.row_at(self.flyout_rows(), self.menu_sub_slot)
        } else {
            self.current_row()
        };
        match row {
            Some(NavRow::Run(run)) => self.nav_run(run, window, cx),
            Some(NavRow::Open(_)) => self.menu_in(cx),
            None => {}
        }
    }

    fn open_top(&mut self, index: usize, cx: &mut Context<Self>) {
        self.close_menus(cx);
        self.menu_root = self.menubar_collapsed;
        self.menu_top = index;
        self.open_menu = Some(index);
        self.menu_slot = self.menu_rows().first().map(|(slot, _)| *slot);
        self.menu_scroll_follow();
        cx.notify();
    }

    fn show_top(&mut self, index: Option<usize>) {
        self.open_flyout(None);
        self.reset_menu_scrolls(self.level(0));
        self.open_menu = index;
        self.menu_slot = None;
        if let Some(index) = index {
            self.menu_top = index;
        }
    }

    fn step_top(&self, delta: isize) -> usize {
        step_menu(Some(self.menu_top), delta).unwrap_or(self.menu_top)
    }

    fn nav_run(&mut self, run: NavRun, window: &mut Window, cx: &mut Context<Self>) {
        self.set_menu_keys(false, cx);
        self.run_nav(run, window, cx);
    }

    pub(crate) fn run_nav(&mut self, run: NavRun, window: &mut Window, cx: &mut Context<Self>) {
        match run {
            NavRun::Action(action) => self.run(action, window, cx),
            NavRun::Layout(name, target) => self.run_layout(name, target, cx),
            NavRun::Workspace(name, target) => self.run_workspace(name, target, cx),
            NavRun::Preset(scope, name, target) => {
                self.run_panel_preset(scope, name, target, window, cx)
            }
            NavRun::PluginPanel(plugin, name, target) => {
                self.run_plugin_panel(&plugin, &name, target, window, cx)
            }
            NavRun::RendererPanel(id, target) => self.run_renderer_panel(&id, target, window, cx),
            NavRun::PanelWindow(def) => self.open_panel_window(def, window, cx),
            NavRun::SaveLayout => self.open_save_dialog(window, cx),
            NavRun::SaveWorkspace => self.open_save_workspace_dialog(window, cx),
            NavRun::KeptLook(path) => restore_kept_look_in_front(path, cx),
        }
    }

    fn row_at(&self, rows: Vec<NavRow>, at: Option<usize>) -> Option<NavRow> {
        nav_row_at(rows, at)
    }

    fn current_row(&self) -> Option<NavRow> {
        let slot = self.menu_slot?;
        self.menu_rows()
            .into_iter()
            .find(|(row, _)| *row == slot)
            .map(|(_, row)| row)
    }

    fn menu_rows(&self) -> Vec<(NavSlot, NavRow)> {
        self.open_menu
            .map(|menu| menu_entry_rows(menu, Shown::live()))
            .unwrap_or_default()
    }

    fn flyout_rows(&self) -> Vec<NavRow> {
        match (self.open_menu, self.open_submenu) {
            (Some(menu), Some(entry)) => submenu_rows(menu, entry),
            _ => Vec::new(),
        }
    }

    fn group_rows(&self) -> Vec<NavRow> {
        self.open_subgroup.map(subgroup_rows).unwrap_or_default()
    }
}

pub(crate) fn nav_row_at(rows: Vec<NavRow>, at: Option<usize>) -> Option<NavRow> {
    rows.into_iter().nth(at?)
}

pub(crate) fn menu_entry_rows(menu: usize, shown: Shown) -> Vec<(NavSlot, NavRow)> {
    let Some(menu) = MENUS.get(menu) else {
        return Vec::new();
    };
    let mut rows = Vec::new();
    for (i, entry) in menu.entries.iter().enumerate() {
        match entry {
            MenuEntry::Item(item) => {
                rows.push(((i, None), NavRow::Run(NavRun::Action(item.action))))
            }
            MenuEntry::Section(_) | MenuEntry::AddonSection(_) => {}
            MenuEntry::Panels(section) if section.group.is_none() => rows.extend(
                catalog::live(section)
                    .panels
                    .iter()
                    .enumerate()
                    .map(|(j, def)| {
                        (
                            (i, Some(j)),
                            NavRow::Run(NavRun::Action(MenuAction::OpenPanel(def))),
                        )
                    }),
            ),
            MenuEntry::PluginsSubmenu { .. } if !shown.plugins => {}
            MenuEntry::RenderersSubmenu { .. } if !shown.renderers => {}
            MenuEntry::KeptLooksSubmenu { .. } if !shown.kept_looks => {}
            _ => rows.push(((i, None), NavRow::Open(i))),
        }
    }
    rows
}

pub(crate) fn submenu_rows(menu: usize, entry: usize) -> Vec<NavRow> {
    let Some(entry) = MENUS.get(menu).and_then(|menu| menu.entries.get(entry)) else {
        return Vec::new();
    };
    match entry {
        MenuEntry::Panels(section) => catalog::live(section)
            .panels
            .iter()
            .map(|def| NavRow::Run(NavRun::Action(MenuAction::OpenPanel(def))))
            .collect(),
        MenuEntry::LayoutsSubmenu {
            target, with_new, ..
        } => {
            let mut rows = Vec::new();
            if *with_new {
                rows.push(NavRow::Run(NavRun::SaveLayout));
            }
            rows.extend(
                rox_core::settings::layouts::all(&Settings::load())
                    .into_iter()
                    .map(|preset| NavRow::Run(NavRun::Layout(preset.name, *target))),
            );
            rows
        }
        MenuEntry::WorkspacesSubmenu {
            target, with_new, ..
        } => {
            let mut rows = Vec::new();
            if *with_new {
                rows.push(NavRow::Run(NavRun::SaveWorkspace));
            }
            let mut entries = crate::workspaces::all();
            if *target == WorkspaceTarget::Overwrite {
                entries.retain(|entry| !entry.builtin);
            }
            rows.extend(
                entries
                    .into_iter()
                    .map(|entry| NavRow::Run(NavRun::Workspace(entry.name, *target))),
            );
            rows
        }
        MenuEntry::PresetsSubmenu { target, .. } => panel_presets::saved()
            .into_iter()
            .map(|entry| NavRow::Run(preset_run(entry, *target)))
            .collect(),
        MenuEntry::KeptLooksSubmenu { .. } => settings::look_history::list()
            .into_iter()
            .map(|kept| NavRow::Run(NavRun::KeptLook(kept.path)))
            .collect(),
        MenuEntry::SpeedSubmenu { .. } => speed_items()
            .into_iter()
            .map(|item| NavRow::Run(NavRun::Action(item.action)))
            .collect(),
        MenuEntry::PitchSubmenu { .. } => pitch_items()
            .into_iter()
            .map(|item| NavRow::Run(NavRun::Action(item.action)))
            .collect(),
        MenuEntry::PluginsSubmenu { target, .. } => plugin_panels()
            .into_iter()
            .map(|panel| NavRow::Run(NavRun::PluginPanel(panel.plugin, panel.key, *target)))
            .collect(),
        MenuEntry::RenderersSubmenu { .. } => renderer_entries()
            .into_iter()
            .map(|entry| NavRow::Run(NavRun::RendererPanel(entry.id, PanelTarget::Open)))
            .collect(),
        MenuEntry::PanelWindowsSubmenu { .. } => {
            panel_window_rows(!panel_presets::saved().is_empty(), Shown::live())
        }
        MenuEntry::Item(_) | MenuEntry::Section(_) | MenuEntry::AddonSection(_) => Vec::new(),
    }
}

fn preset_run(entry: PresetEntry, target: PanelTarget) -> NavRun {
    NavRun::Preset(
        panel_presets::save_scope(&entry.scope),
        entry.preset.name,
        target,
    )
}

/// New Window from Panel's rows in the Panels menu's order: the built-in groups, then
/// Plugins and Renderers, then Presets. Group 0 is Presets.
pub(crate) fn panel_window_rows(presets: bool, shown: Shown) -> Vec<NavRow> {
    let mut rows = Vec::new();

    for (i, section) in catalog::menu_sections().enumerate() {
        match section.group {
            None => rows.extend(
                section
                    .panels
                    .iter()
                    .map(|def| NavRow::Run(NavRun::PanelWindow(def))),
            ),
            Some(_) => rows.push(NavRow::Open(i + 1)),
        }
    }
    if shown.plugins {
        rows.push(NavRow::Open(plugins_group()));
    }
    if shown.renderers {
        rows.push(NavRow::Open(renderers_group()));
    }
    if presets {
        rows.push(NavRow::Open(0));
    }
    rows
}

pub(crate) fn plugins_group() -> usize {
    1 + catalog::menu_sections().count()
}

pub(crate) fn renderers_group() -> usize {
    plugins_group() + 1
}

pub(crate) fn subgroup_rows(group: usize) -> Vec<NavRow> {
    if group == renderers_group() {
        return renderer_entries()
            .into_iter()
            .map(|entry| NavRow::Run(NavRun::RendererPanel(entry.id, PanelTarget::NewWindow)))
            .collect();
    }
    if group == plugins_group() {
        return plugin_panels()
            .into_iter()
            .map(|panel| {
                NavRow::Run(NavRun::PluginPanel(
                    panel.plugin,
                    panel.key,
                    PanelTarget::NewWindow,
                ))
            })
            .collect();
    }

    let presets = panel_presets::saved();
    if group == 0 {
        return presets
            .into_iter()
            .map(|entry| NavRow::Run(preset_run(entry, PanelTarget::NewWindow)))
            .collect();
    }
    catalog::menu_sections()
        .nth(group - 1)
        .map(|section| {
            section
                .panels
                .iter()
                .map(|def| NavRow::Run(NavRun::PanelWindow(def)))
                .collect()
        })
        .unwrap_or_default()
}

impl Workspace {
    fn nav_on(&self, entry: usize, row: Option<usize>) -> bool {
        self.menu_slot == Some((entry, row))
    }

    fn nav_sub(&self, row: usize) -> bool {
        self.menu_sub_slot == Some(row)
    }

    fn nav_on_group(&self, group: usize) -> bool {
        matches!(
            self.row_at(self.flyout_rows(), self.menu_sub_slot),
            Some(NavRow::Open(open)) if open == group
        )
    }

    fn nav_group(&self, group: usize, row: usize) -> bool {
        self.open_subgroup == Some(group) && self.menu_group_slot == Some(row)
    }

    pub(crate) fn note_menubar_hover(&mut self, hovered: bool, cx: &mut Context<Self>) {
        if !self.menubar_pinned {
            return;
        }
        if hovered {
            self.menubar_touched = true;
        } else if self.menubar_touched && self.open_menu.is_none() {
            self.unpin_menubar(cx);
        }
    }

    // `+ use<>`: these return owned elements while the caller still holds `cx`.
    fn menu_button(
        &self,
        index: usize,
        menu: &'static Menu,
        letter: Option<std::ops::Range<usize>>,
        cx: &mut Context<Self>,
    ) -> impl IntoElement + use<> {
        let open = self.open_menu == Some(index);
        let cursor = self.menubar_keys && self.menu_top == index;
        div()
            .relative()
            .h_full()
            .px(tokens::SPACE_MD)
            .flex()
            .items_center()
            .cursor_pointer()
            .when(open || cursor, |d| d.bg(palette::bg_control_active()))
            .hover(|d| d.bg(palette::bg_menu_hover()))
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(move |this, _, _, cx| {
                    let reopen = this.open_menu != Some(index);
                    this.close_menus(cx);
                    if reopen {
                        this.open_menu = Some(index);
                        this.menu_top = index;
                    }
                }),
            )
            .when(open, |d| {
                d.on_mouse_down_out(cx.listener(|this, _, _, cx| this.close_menus(cx)))
            })
            .child(menu_label(menu.label, letter))
            .when(open, |d| {
                d.child(Self::dropdown_at(self.dropdown(menu, cx)))
            })
    }

    fn collapsed_button(&self, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let open = self.menu_root;
        div()
            .relative()
            .h_full()
            .px(tokens::SPACE_MD)
            .flex()
            .items_center()
            .cursor_pointer()
            .when(open, |d| d.bg(palette::bg_control_active()))
            .hover(|d| d.bg(palette::bg_menu_hover()))
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(|this, _, _, cx| {
                    let reopen = !this.menu_root;
                    this.close_menus(cx);
                    this.menu_root = reopen;
                }),
            )
            .when(open, |d| {
                d.on_mouse_down_out(cx.listener(|this, _, _, cx| this.close_menus(cx)))
            })
            .child(
                svg()
                    .path(icons::MENU)
                    .size(px(14.))
                    .text_color(palette::text_muted()),
            )
            .when(open, |d| d.child(Self::dropdown_at(self.root_menu(cx))))
    }

    fn root_menu(&self, cx: &mut Context<Self>) -> Div {
        let letters = self.menubar_keys.then(mnemonics).unwrap_or_default();
        let list = self.menu_list(0).children(bar_menus().into_iter().map(|i| {
            let letter = letters.get(i).cloned().flatten().map(|(range, _)| range);
            self.root_row(i, &MENUS[i], letter, cx)
        }));
        self.menu_frame(0, px(160.), list)
            .child(self.menu_surface_capture(0, cx))
    }

    fn root_row(
        &self,
        index: usize,
        menu: &'static Menu,
        letter: Option<std::ops::Range<usize>>,
        cx: &mut Context<Self>,
    ) -> impl IntoElement + use<> {
        let open = self.open_menu == Some(index);
        let cursor = self.menubar_keys && self.menu_top == index;
        div()
            .id(("menu-root", index))
            .relative()
            .px(tokens::SPACE_MD)
            .py(tokens::SPACE_XS)
            .cursor_pointer()
            .when(open || cursor, nav_lit)
            .hover(|d| d.bg(palette::bg_control_hover_opaque()))
            .on_mouse_move(cx.listener(move |this, ev: &MouseMoveEvent, window, cx| {
                this.point_at_root(index, ev.position, window, cx);
            }))
            .flex()
            .flex_row()
            .items_center()
            .justify_between()
            .gap(tokens::SPACE_SM)
            .child(menu_label(menu.label, letter))
            .child(
                svg()
                    .path(icons::CHEVRON_RIGHT)
                    .size_3()
                    .text_color(palette::text_muted()),
            )
            .when(open, |d| {
                d.child(Self::flyout_at(
                    self.flyout_left(0),
                    self.dropdown(menu, cx),
                ))
            })
    }

    pub(crate) fn menubar(&self, revealed: bool, window: &Window, cx: &mut Context<Self>) -> Div {
        let native_menus = cfg!(target_os = "macos");
        rox_panel_kit::titlebar(div())
            .relative()
            .flex()
            .flex_row()
            .w_full()
            .h(px(MENU_BAR_H))
            .flex_none()
            .bg(palette::bg_menubar())
            .border_b_1()
            .border_color(palette::border())
            .cursor_grab()
            .when(!native_menus, |d| d.child(self.menubar_capture(cx)))
            .children(self.traffic_lights(window, cx))
            .children(self.mini_button(cx).map(bar_control))
            .child(bar_control(self.design_toggle(cx)))
            .when(!native_menus && self.menubar_collapsed, |d| {
                d.child(bar_control(self.collapsed_button(cx)))
            })
            .when(!native_menus && !self.menubar_collapsed, |d| {
                let letters = self.menubar_keys.then(mnemonics).unwrap_or_default();
                d.children(bar_menus().into_iter().map(|i| {
                    let letter = letters.get(i).cloned().flatten().map(|(range, _)| range);
                    bar_control(self.menu_button(i, &MENUS[i], letter, cx))
                }))
            })
            .child(div().flex_1().h_full())
            .child(self.library_status(window, cx))
            .children(self.window_buttons(revealed, window, cx))
    }

    /// A bar that slides in covers the layout's own buttons, so it always has them. One that's
    /// always there has them when nothing in the layout can close the window.
    fn window_buttons(
        &self,
        revealed: bool,
        window: &Window,
        cx: &mut Context<Self>,
    ) -> Option<impl IntoElement + use<>> {
        if cfg!(target_os = "macos") || settings::os_decorations() {
            return None;
        }
        if !revealed && self.layout_closes(cx) {
            return None;
        }

        let close = cx.listener(|this: &mut Workspace, _: &MouseDownEvent, window, cx| {
            this.run(MenuAction::CloseWindow, window, cx);
        });
        Some(
            div()
                .flex()
                .flex_row()
                .items_center()
                .h_full()
                .flex_none()
                .gap(tokens::SPACE_XS)
                .px(tokens::SPACE_SM)
                .children(rox_panel_kit::icon_controls(window, close).map(bar_control)),
        )
    }

    fn design_toggle(&self, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let on = settings::design_mode();

        panel::Tip::keyed(
            "design-mode-toggle",
            rox_i18n::t!("menubar-design-mode-tip"),
        )
        .action(&ToggleDesignMode, Some("Workspace"))
        .apply(
            div()
                .h_full()
                .px(tokens::SPACE_MD)
                .flex()
                .items_center()
                .cursor_pointer()
                .when(on, |d| d.bg(palette::bg_control_active()))
                .hover(|d| d.bg(palette::bg_menu_hover()))
                .on_mouse_down(
                    MouseButton::Left,
                    cx.listener(|this, _, window, cx| {
                        this.run(MenuAction::ToggleDesignMode, window, cx)
                    }),
                )
                .child(
                    svg()
                        .path(icons::LAYOUT_DASHBOARD)
                        .size(px(14.))
                        .text_color(if on {
                            palette::accent()
                        } else {
                            palette::text_muted()
                        }),
                ),
        )
    }

    fn menubar_capture(&self, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let view = cx.entity();
        canvas(
            move |bounds, window, cx| {
                let viewport_h = window.viewport_size().height;
                view.update(cx, |this, _| {
                    this.menubar_bounds = Some(bounds);
                    this.menu_viewport_h = viewport_h;
                });
            },
            |_, _, _, _| {},
        )
        .absolute()
        .size_full()
    }

    fn menubar_fit_capture(&self, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let view = cx.entity();
        canvas(
            move |bounds, window, cx| {
                view.update(cx, |this, cx| {
                    this.note_menubar_fit(bounds.origin.x, window, cx)
                });
            },
            |_, _, _, _| {},
        )
        .w_0()
        .h_full()
        .flex_none()
    }

    fn note_menubar_fit(&mut self, end_x: Pixels, window: &mut Window, cx: &mut Context<Self>) {
        let Some(bar) = self.menubar_bounds else {
            return;
        };
        let collapse = if self.menubar_collapsed {
            bar.size.width < self.menubar_need_w + px(8.)
        } else {
            self.menubar_need_w = end_x - bar.origin.x + tokens::SPACE_MD;
            self.menubar_need_w > bar.size.width + px(0.5)
        };
        if collapse != self.menubar_collapsed {
            self.menubar_collapsed = collapse;
            self.close_menus(cx);

            // In prepaint a notify schedules no frame, so the frame is asked for here.
            cx.on_next_frame(window, |_, _, cx| cx.notify());
        }
    }

    fn traffic_lights(
        &self,
        window: &Window,
        cx: &mut Context<Self>,
    ) -> Option<impl IntoElement + use<>> {
        if !cfg!(target_os = "macos") || settings::os_decorations() {
            return None;
        }
        let close = cx.listener(|this: &mut Workspace, _: &MouseDownEvent, window, cx| {
            this.run(MenuAction::CloseWindow, window, cx);
        });
        Some(
            div()
                .flex()
                .flex_row()
                .items_center()
                .h_full()
                .flex_none()
                .gap(tokens::SPACE_SM)
                .px(tokens::SPACE_MD)
                .children(rox_panel_kit::traffic_lights(window, close).map(bar_control)),
        )
    }

    fn library_status(&self, window: &Window, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let (busy, status, failure, can_rescan, scanning) = {
            let library = self.state.library.read(cx);
            (
                library.busy(),
                library.status(),
                library.failure_held(),
                library.can_rescan(),
                library.scanning(),
            )
        };
        let idle = busy.is_none();
        let buttons = settings::menubar_buttons();

        // A failed write stands alone: the selection's count would push its reason off the end.
        let selection = (idle && !failure)
            .then_some(self.selection_status)
            .flatten();
        let status = match selection {
            Some((picked, None)) => SharedString::from(format!(
                "{status} ({})",
                rox_i18n::t!("status-count-selected", count = picked as u64)
            )),

            Some((picked, Some(total_ms))) => SharedString::from(format!(
                "{status} ({} / {})",
                rox_i18n::t!("status-count-selected", count = picked as u64),
                rox_panel_api::group_head::fmt_total(total_ms)
            )),

            None => status,
        };

        div()
            .flex()
            .flex_row()
            .items_center()
            .flex_shrink()
            .min_w_0()
            .gap(tokens::SPACE_SM)
            .px(tokens::SPACE_MD)
            .on_mouse_down(
                MouseButton::Right,
                cx.listener(|this, event: &MouseDownEvent, window, cx| {
                    this.open_buttons_menu(event.position, window, cx);
                }),
            )
            .when_some(crate::startup::updates::available(), |d, version| {
                d.child(bar_control(self.update_chip(version, cx)))
            })
            .when_some(
                Some(crate::addons::chip_count()).filter(|&count| count > 0),
                |d, count| d.child(bar_control(self.addons_chip(count))),
            )
            .when(!status.is_empty(), |d| {
                let library = self.state.library.clone();
                let picked = self.state.selection.clone();
                d.child(
                    div()
                        .id("library-status")
                        .flex_shrink()
                        .min_w(if self.menubar_collapsed {
                            px(0.)
                        } else {
                            px(64.)
                        })
                        .max_w(px(if failure { 960. } else { 480. }))
                        .truncate()
                        .text_color(palette::text_muted())
                        .when(scanning, |d| d.text_xs())
                        .when(idle, |d| {
                            d.tooltip(move |_window, cx| {
                                if selection.is_some() {
                                    rox_panels::status::selection_tooltip(&library, &picked, cx)
                                } else {
                                    rox_panels::status::library_tooltip(&library, cx)
                                }
                            })
                        })
                        .child(status),
                )
            })
            .when_some(busy, |d, label| {
                let mut badge = div()
                    .flex()
                    .flex_row()
                    .flex_none()
                    .items_center()
                    .gap(tokens::SPACE_XS)
                    .pl(tokens::SPACE_SM)
                    .pr(if scanning {
                        CHIP_CLOSE_INSET
                    } else {
                        tokens::SPACE_SM
                    })
                    .py(px(2.))
                    .rounded_full()
                    .bg(palette::accent())
                    .text_xs()
                    .text_color(palette::text_on_accent());
                badge
                    .text_style()
                    .get_or_insert_with(Default::default)
                    .font_features = Some(FontFeatures(Arc::new(vec![("tnum".into(), 1)])));

                let library = self.state.library.clone();
                let mark = rox_panel_api::spin::Spinner::new()
                    .xsmall()
                    .color(palette::text_on_accent().into());
                d.child(badge.child(mark).child(label).when(scanning, |badge| {
                    badge.child(chip_close(
                        Some(panel::Tip::keyed(
                            "menubar-stop-scan",
                            rox_i18n::t!("menubar-stop-scan-tip"),
                        )),
                        move |cx| library.update(cx, |library, cx| library.abort_scan(cx)),
                    ))
                }))
            })
            .when(buttons.rescan && can_rescan && idle, |d| {
                d.child(bar_control(panel::icon_control_sized(
                    icons::REFRESH_CW,
                    px(12.),
                    palette::text_muted(),
                    panel::Tip::keyed("menubar-rescan", rox_i18n::t!("menubar-rescan-tip")),
                    |this: &mut Workspace, cx| {
                        this.state
                            .library
                            .update(cx, |library, cx| library.rescan(cx));
                    },
                    cx,
                )))
            })
            .when(buttons.tasks, |d| {
                d.child(bar_control(crate::tasks_window::control(cx)))
            })
            .children(lowered_mark())
            .when(buttons.sleep, |d| {
                d.child(bar_control(self.sleep_control(cx)))
            })
            .when_some(self.status_menu.as_ref(), |d, (at, menu, _)| {
                d.child(
                    deferred(
                        anchored().child(
                            div()
                                .w(window.bounds().size.width)
                                .h(window.bounds().size.height)
                                .occlude()
                                .child(
                                    anchored()
                                        .position(*at)
                                        .snap_to_window_with_margin(px(8.))
                                        .child(menu.clone()),
                                ),
                        ),
                    )
                    .with_priority(1),
                )
            })
            .when(!cfg!(target_os = "macos"), |d| {
                d.child(self.menubar_fit_capture(cx))
            })
    }

    fn sleep_control(&self, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let left = sleep_minutes_left(
            self.state
                .player
                .read(cx)
                .sleep_remaining()
                .map(|left| left.as_secs()),
        );
        let (tip, color) = match left {
            Some(minutes) => (
                rox_i18n::t!("playback-sleep-tip-remaining", minutes = minutes),
                palette::accent(),
            ),
            None => (rox_i18n::t!("playback-sleep-tip"), palette::text_muted()),
        };
        panel::Tip::keyed("sleep-timer", tip).apply(
            div()
                .flex_none()
                .p(tokens::ICON_PAD)
                .rounded(tokens::RADIUS)
                .hover(|d| d.bg(palette::bg_control()))
                .cursor_pointer()
                .child(
                    svg()
                        .path(icons::MOON)
                        .size(px(12.))
                        .flex_none()
                        .text_color(color),
                )
                .on_mouse_down(
                    MouseButton::Left,
                    cx.listener(|this, event: &MouseDownEvent, window, cx| {
                        this.open_sleep_menu(event.position, window, cx);
                    }),
                ),
        )
    }

    fn open_sleep_menu(&mut self, at: Point<Pixels>, window: &mut Window, cx: &mut Context<Self>) {
        const PICKS: [(&str, SleepPick); 4] = [
            ("playback-sleep-15", SleepPick::Min15),
            ("playback-sleep-30", SleepPick::Min30),
            ("playback-sleep-60", SleepPick::Min60),
            ("playback-sleep-90", SleepPick::Min90),
        ];
        let sleep = self
            .state
            .player
            .read(cx)
            .sleep_remaining()
            .map(|left| left.as_secs());
        let weak = cx.entity().downgrade();
        let menu = PopupMenu::build(window, cx, move |mut menu, _, _| {
            let row = |label: SharedString, icon: &'static str, pick: SleepPick| {
                let weak = weak.clone();
                gpui_component::menu::PopupMenuItem::new(label)
                    .icon(Icon::default().path(icon))
                    .on_click(move |_, window, cx| {
                        weak.update(cx, |this, cx| this.run(MenuAction::Sleep(pick), window, cx))
                            .ok();
                    })
            };
            for (label, pick) in PICKS {
                menu = menu.item(row(rox_i18n::t_static(label).into(), icons::MOON, pick));
            }
            menu.separator()
                .item(row(sleep_off_label(sleep), icons::CLOCK, SleepPick::Off))
        });
        self.show_status_menu(at, menu, window, cx);
    }

    fn open_buttons_menu(
        &mut self,
        at: Point<Pixels>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let current = settings::menubar_buttons();
        let rows: [(&str, ButtonField); 3] = [
            ("menubar-button-tasks", |b| &mut b.tasks),
            ("menubar-button-sleep", |b| &mut b.sleep),
            ("menubar-button-rescan", |b| &mut b.rescan),
        ];
        let menu = PopupMenu::build(window, cx, move |mut menu, _, _| {
            for (label, field) in rows {
                let mut probe = current;
                let checked = *field(&mut probe);
                menu = menu.item(
                    gpui_component::menu::PopupMenuItem::new(rox_i18n::t_static(label))
                        .checked(checked)
                        .on_click(move |_, _, cx| {
                            let mut running = settings::menubar_buttons();
                            Settings::update(|s| {
                                let file = &mut s.look.bundle.appearance.menubar_buttons;
                                flip_button(field, &mut running, file);
                            });
                            settings::set_menubar_buttons(running, cx);
                        }),
                );
            }
            menu
        });
        self.show_status_menu(at, menu, window, cx);
    }

    fn show_status_menu(
        &mut self,
        at: Point<Pixels>,
        menu: Entity<PopupMenu>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        menu.focus_handle(cx).focus(window);
        let subscription = cx.subscribe(&menu, |this, _, _: &DismissEvent, cx| {
            this.status_menu = None;
            cx.notify();
        });
        self.status_menu = Some((at, menu, subscription));
        cx.notify();
    }

    fn update_chip(&self, version: String, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let dismiss_version = version.clone();

        menubar_chip(
            panel::Tip::keyed(
                "update-chip",
                rox_i18n::t!("about-version-available", version = version),
            ),
            rox_i18n::t!("menu-update-available"),
            cx.listener(|this, _, _, cx| {
                crate::startup::about_window::open(this.state.clone(), cx);
            }),
            move |_| crate::startup::updates::dismiss(dismiss_version.clone()),
        )
    }

    fn addons_chip(&self, count: usize) -> impl IntoElement + use<> {
        menubar_chip(
            panel::Tip::keyed("addons-chip", rox_i18n::t!("addons-updates-chip-tip")),
            rox_i18n::t!("addons-updates-chip", count = count as u64),
            |_, _, cx| crate::addons_window::open_updates(cx),
            crate::addons::dismiss_chip,
        )
    }

    fn menu_surface_capture(
        &self,
        level: usize,
        cx: &mut Context<Self>,
    ) -> impl IntoElement + use<> {
        let view = cx.entity();
        canvas(
            move |bounds, window, cx| {
                let viewport = window.viewport_size();
                view.update(cx, |this, _| {
                    this.menu_surfaces[level] = Some(bounds);
                    this.menu_viewport_w = viewport.width;
                    this.menu_viewport_h = viewport.height;
                })
            },
            |_, _, _, _| {},
        )
        .absolute()
        .size_full()
    }

    fn flyout_left(&self, level: usize) -> bool {
        flyout_leftward(&self.menu_surfaces, level, self.menu_viewport_w)
    }

    fn level(&self, level: usize) -> usize {
        level + usize::from(self.menubar_collapsed)
    }

    fn menu_fit(&self, level: usize) -> Pixels {
        let border = px(2.);
        if level == 0 {
            let bar_bottom = self
                .menubar_bounds
                .map(|bar| bar.bottom())
                .unwrap_or(px(MENU_BAR_H));
            self.menu_viewport_h - bar_bottom - MENU_MARGIN - border
        } else {
            self.menu_viewport_h - MENU_MARGIN * 2. - border
        }
    }

    fn menu_list(&self, level: usize) -> Stateful<Div> {
        let fit = self.menu_fit(level);
        div()
            .id(("menu-list", level))
            .flex()
            .flex_col()
            .py(tokens::SPACE_XS)
            .when(fit > Pixels::ZERO, |d| d.max_h(fit))
            .overflow_y_scroll()
            .track_scroll(&self.menu_scrolls[level])
    }

    fn menu_frame(&self, level: usize, min_w: Pixels, list: impl IntoElement) -> Div {
        div()
            .relative()
            .min_w(min_w)
            .flex()
            .flex_col()
            .bg(palette::bg_menu_opaque())
            .border_1()
            .border_color(palette::border_light())
            .shadow_md()
            .occlude()
            .child(list)
            .child(self.menu_aims[level].surface())
            .child(
                div()
                    .absolute()
                    .inset_0()
                    .child(Scrollbar::vertical(&self.menu_scrolls[level])),
            )
    }

    fn dropdown_at(frame: Div) -> impl IntoElement {
        deferred(
            div().absolute().left_0().top(px(MENU_BAR_H)).child(
                anchored()
                    .snap_to_window_with_margin(MENU_MARGIN)
                    .child(frame),
            ),
        )
    }

    fn flyout_at(leftward: bool, frame: Div) -> impl IntoElement {
        let corner = if leftward {
            Corner::TopRight
        } else {
            Corner::TopLeft
        };
        deferred(
            flyout_side(div().absolute(), leftward).top(px(-5.)).child(
                anchored()
                    .anchor(corner)
                    .snap_to_window_with_margin(MENU_MARGIN)
                    .child(frame),
            ),
        )
    }

    fn menu_scroll_follow(&self) {
        let (level, child) = if self.open_subgroup.is_some() {
            (self.level(2), self.menu_group_slot)
        } else if self.open_submenu.is_some() {
            (self.level(1), self.menu_sub_slot)
        } else if let Some(menu) = self.open_menu {
            let child = self.menu_slot.and_then(|slot| {
                MENUS
                    .get(menu)
                    .map(|menu| dropdown_child_index(menu, slot, Shown::live()))
            });
            (self.level(0), child)
        } else {
            return;
        };
        if let Some(child) = child {
            self.menu_scrolls[level].scroll_to_item(child);
        }
    }

    fn reset_menu_scrolls(&self, level: usize) {
        for scroll in &self.menu_scrolls[level..] {
            scroll.set_offset(point(Pixels::ZERO, Pixels::ZERO));
        }
    }

    fn dropdown(&self, menu: &'static Menu, cx: &mut Context<Self>) -> Div {
        let level = self.level(0);
        let list =
            self.menu_list(level)
                .children(menu.entries.iter().enumerate().flat_map(
                    |(i, entry)| -> Vec<AnyElement> {
                        match entry {
                            MenuEntry::Item(item) => vec![
                                self.action_item(*item, cx)
                                    .id(("menu-entry", i))
                                    .on_mouse_move(cx.listener(
                                        |this, ev: &MouseMoveEvent, window, cx| {
                                            this.point_at_entry(None, ev.position, window, cx);
                                        },
                                    ))
                                    .when(self.nav_on(i, None), nav_lit)
                                    .into_any_element(),
                            ],
                            MenuEntry::AddonSection(_) if !addons_show() => Vec::new(),
                            MenuEntry::Section(label) | MenuEntry::AddonSection(label) => {
                                vec![menu_section(label).into_any_element()]
                            }
                            MenuEntry::Panels(section) => match section.group {
                                None => catalog::live(section)
                                    .panels
                                    .iter()
                                    .enumerate()
                                    .map(|(j, def)| {
                                        self.action_item(panel_menu_item(def), cx)
                                            .id(("panel-entry", j))
                                            .on_mouse_move(cx.listener(
                                                |this, ev: &MouseMoveEvent, window, cx| {
                                                    this.point_at_entry(
                                                        None,
                                                        ev.position,
                                                        window,
                                                        cx,
                                                    );
                                                },
                                            ))
                                            .when(self.nav_on(i, Some(j)), nav_lit)
                                            .into_any_element()
                                    })
                                    .collect(),
                                Some((label, icon)) => vec![
                                    self.submenu_row(
                                        i,
                                        label,
                                        icon,
                                        px(160.),
                                        panel_items(catalog::live(section).panels),
                                        cx,
                                    )
                                    .into_any_element(),
                                ],
                            },
                            MenuEntry::SpeedSubmenu { label, icon } => vec![
                                self.submenu_row(i, label, icon, px(180.), speed_items(), cx)
                                    .into_any_element(),
                            ],
                            MenuEntry::PitchSubmenu { label, icon } => vec![
                                self.submenu_row(i, label, icon, px(180.), pitch_items(), cx)
                                    .into_any_element(),
                            ],
                            MenuEntry::LayoutsSubmenu {
                                label,
                                icon,
                                target,
                                with_new,
                            } => vec![
                                self.layouts_submenu_row(i, label, icon, *target, *with_new, cx)
                                    .into_any_element(),
                            ],
                            MenuEntry::WorkspacesSubmenu {
                                label,
                                icon,
                                target,
                                with_new,
                            } => vec![
                                self.workspaces_submenu_row(i, label, icon, *target, *with_new, cx)
                                    .into_any_element(),
                            ],
                            MenuEntry::PresetsSubmenu {
                                label,
                                icon,
                                target,
                            } => vec![
                                self.presets_submenu_row(i, label, icon, *target, cx)
                                    .into_any_element(),
                            ],
                            MenuEntry::PanelWindowsSubmenu { label, icon } => vec![
                                self.panel_windows_submenu_row(i, label, icon, cx)
                                    .into_any_element(),
                            ],
                            MenuEntry::KeptLooksSubmenu { .. } if !kept_looks_show() => Vec::new(),
                            MenuEntry::KeptLooksSubmenu { label, icon } => vec![
                                self.kept_looks_submenu_row(i, label, icon, cx)
                                    .into_any_element(),
                            ],
                            MenuEntry::PluginsSubmenu { .. } if !plugins_show() => Vec::new(),
                            MenuEntry::PluginsSubmenu {
                                label,
                                icon,
                                target,
                            } => vec![
                                self.plugins_submenu_row(i, label, icon, *target, cx)
                                    .into_any_element(),
                            ],
                            MenuEntry::RenderersSubmenu { .. } if !renderers_show() => Vec::new(),
                            MenuEntry::RenderersSubmenu { label, icon } => vec![
                                self.renderers_submenu_row(i, label, icon, cx)
                                    .into_any_element(),
                            ],
                        }
                    },
                ));
        self.menu_frame(level, px(180.), list)
            .child(self.menu_surface_capture(level, cx))
    }

    fn action_item(&self, item: MenuItem, cx: &mut Context<Self>) -> Div {
        let action = item.action;
        let player = self.state.player.read(cx);
        let checked = menu_item_checked(action, player);
        let (is_playing, ab) = (player.is_playing(), player.ab_state());
        let sleep = player.sleep_remaining().map(|left| left.as_secs());
        let (label, icon) = menu_item_display(item, is_playing, ab, sleep);
        div()
            .px(tokens::SPACE_MD)
            .py(tokens::SPACE_XS)
            .cursor_pointer()
            .hover(|d| d.bg(palette::bg_control_hover_opaque()))
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(move |this, _, window, cx| {
                    this.picked(cx);
                    this.run(action, window, cx);
                }),
            )
            .flex()
            .flex_row()
            .items_center()
            .gap(tokens::SPACE_SM)
            .child(
                svg()
                    .path(icon)
                    .size_3p5()
                    .text_color(palette::text_muted()),
            )
            .child(label)
            .when_some(shortcut_for(action), |d, keys| {
                d.child(div().flex_1().min_w(px(24.))).child(
                    div()
                        .text_xs()
                        .text_color(palette::text_muted())
                        .child(keys),
                )
            })
            .when(checked, |d| {
                d.child(div().flex_1().min_w(px(24.))).child(
                    svg()
                        .path(icons::CHECK)
                        .size_3()
                        .text_color(palette::text_muted()),
                )
            })
            .when(signal_marked(action), |d| {
                d.child(div().flex_1().min_w(px(24.))).child(
                    svg()
                        .path(icons::AUDIO_WAVEFORM)
                        .size_3()
                        .text_color(palette::text_faint()),
                )
            })
    }

    fn submenu_row(
        &self,
        index: usize,
        label: &'static str,
        icon: &'static str,
        width: Pixels,
        items: Vec<MenuItem>,
        cx: &mut Context<Self>,
    ) -> impl IntoElement + use<> {
        let open = self.open_submenu == Some(index);
        div()
            .id(("menu-entry", index))
            .relative()
            .px(tokens::SPACE_MD)
            .py(tokens::SPACE_XS)
            .cursor_pointer()
            .when(open || self.nav_on(index, None), nav_lit)
            .hover(|d| d.bg(palette::bg_control_hover_opaque()))
            .on_mouse_move(cx.listener(move |this, ev: &MouseMoveEvent, window, cx| {
                this.point_at_entry(Some(index), ev.position, window, cx);
            }))
            .flex()
            .flex_row()
            .items_center()
            .justify_between()
            .gap(tokens::SPACE_SM)
            .child(
                div()
                    .flex()
                    .flex_row()
                    .items_center()
                    .gap(tokens::SPACE_SM)
                    .child(
                        svg()
                            .path(icon)
                            .size_3p5()
                            .text_color(palette::text_muted()),
                    )
                    .child(rox_i18n::t!(label)),
            )
            .child(
                svg()
                    .path(icons::CHEVRON_RIGHT)
                    .size_3()
                    .text_color(palette::text_muted()),
            )
            .when(open, |d| {
                let level = self.level(1);
                let list = self
                    .menu_list(level)
                    .children(items.into_iter().enumerate().map(|(row, item)| {
                        self.action_item(item, cx).when(self.nav_sub(row), nav_lit)
                    }));
                d.child(Self::flyout_at(
                    self.flyout_left(self.level(0)),
                    self.menu_frame(level, width, list),
                ))
            })
    }

    fn layouts_submenu_row(
        &self,
        index: usize,
        label: &'static str,
        icon: &'static str,
        target: LayoutTarget,
        with_new: bool,
        cx: &mut Context<Self>,
    ) -> impl IntoElement + use<> {
        let open = self.open_submenu == Some(index);
        div()
            .id(("menu-entry", index))
            .relative()
            .px(tokens::SPACE_MD)
            .py(tokens::SPACE_XS)
            .cursor_pointer()
            .when(open || self.nav_on(index, None), nav_lit)
            .hover(|d| d.bg(palette::bg_control_hover_opaque()))
            .on_mouse_move(cx.listener(move |this, ev: &MouseMoveEvent, window, cx| {
                this.point_at_entry(Some(index), ev.position, window, cx);
            }))
            .flex()
            .flex_row()
            .items_center()
            .justify_between()
            .gap(tokens::SPACE_SM)
            .child(
                div()
                    .flex()
                    .flex_row()
                    .items_center()
                    .gap(tokens::SPACE_SM)
                    .child(
                        svg()
                            .path(icon)
                            .size_3p5()
                            .text_color(palette::text_muted()),
                    )
                    .child(rox_i18n::t!(label)),
            )
            .child(
                svg()
                    .path(icons::CHEVRON_RIGHT)
                    .size_3()
                    .text_color(palette::text_muted()),
            )
            .when(open, |d| {
                let presets = &self.menu_layouts;
                let level = self.level(1);
                let mut flyout = self.menu_list(level);
                if with_new {
                    flyout = flyout.child(self.save_new_item(cx).when(self.nav_sub(0), nav_lit));
                }
                if presets.is_empty() {
                    if !with_new {
                        flyout = flyout.child(
                            div()
                                .px(tokens::SPACE_MD)
                                .py(tokens::SPACE_XS)
                                .text_color(palette::text_muted())
                                .child(rox_i18n::t!("menu-no-layouts")),
                        );
                    }
                } else {
                    flyout = flyout.children(presets.iter().enumerate().map(|(row, name)| {
                        self.layout_item(name.clone(), target, cx)
                            .when(self.nav_sub(row + usize::from(with_new)), nav_lit)
                    }));
                }
                d.child(Self::flyout_at(
                    self.flyout_left(self.level(0)),
                    self.menu_frame(level, px(180.), flyout),
                ))
            })
    }

    fn save_new_item(&self, cx: &mut Context<Self>) -> Div {
        div()
            .px(tokens::SPACE_MD)
            .py(tokens::SPACE_XS)
            .cursor_pointer()
            .hover(|d| d.bg(palette::bg_control_hover_opaque()))
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(|this, _, window, cx| {
                    this.picked(cx);
                    this.open_save_dialog(window, cx);
                }),
            )
            .flex()
            .flex_row()
            .items_center()
            .gap(tokens::SPACE_SM)
            .child(
                svg()
                    .path(icons::PLUS)
                    .size_3p5()
                    .text_color(palette::text_muted()),
            )
            .child(rox_i18n::t!("menu-new-ellipsis"))
    }

    fn layout_item(&self, name: String, target: LayoutTarget, cx: &mut Context<Self>) -> Div {
        let label = SharedString::from(name.clone());
        div()
            .px(tokens::SPACE_MD)
            .py(tokens::SPACE_XS)
            .cursor_pointer()
            .hover(|d| d.bg(palette::bg_control_hover_opaque()))
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(move |this, _, _, cx| {
                    this.picked(cx);
                    this.run_layout(name.clone(), target, cx);
                }),
            )
            .flex()
            .flex_row()
            .items_center()
            .gap(tokens::SPACE_SM)
            .child(
                svg()
                    .path(icons::LAYOUT_DASHBOARD)
                    .size_3p5()
                    .text_color(palette::text_muted()),
            )
            .child(label)
    }

    fn presets_submenu_row(
        &self,
        index: usize,
        label: &'static str,
        icon: &'static str,
        target: PanelTarget,
        cx: &mut Context<Self>,
    ) -> impl IntoElement + use<> {
        let open = self.open_submenu == Some(index);
        let lit = open || self.nav_on(index, None);
        submenu_shell(index, label, icon, lit, cx).when(open, |d| {
            let presets = panel_presets::saved();
            let level = self.level(1);
            let list = self.menu_list(level);
            let list = if presets.is_empty() {
                list.child(flyout_note(rox_i18n::t!("menu-no-presets")))
            } else {
                list.children(presets.into_iter().enumerate().map(|(row, preset)| {
                    self.preset_item(preset, target, cx)
                        .when(self.nav_sub(row), nav_lit)
                }))
            };
            d.child(Self::flyout_at(
                self.flyout_left(self.level(0)),
                self.menu_frame(level, px(180.), list),
            ))
        })
    }

    fn plugins_submenu_row(
        &self,
        index: usize,
        label: &'static str,
        icon: &'static str,
        target: PanelTarget,
        cx: &mut Context<Self>,
    ) -> impl IntoElement + use<> {
        let open = self.open_submenu == Some(index);
        let lit = open || self.nav_on(index, None);
        submenu_shell(index, label, icon, lit, cx).when(open, |d| {
            let level = self.level(1);
            let list = self
                .menu_list(level)
                .children(plugin_panels().into_iter().enumerate().map(|(row, panel)| {
                    self.plugin_item(panel, target, cx)
                        .when(self.nav_sub(row), nav_lit)
                }));
            d.child(Self::flyout_at(
                self.flyout_left(self.level(0)),
                self.menu_frame(level, px(200.), list),
            ))
        })
    }

    fn renderers_submenu_row(
        &self,
        index: usize,
        label: &'static str,
        icon: &'static str,
        cx: &mut Context<Self>,
    ) -> impl IntoElement + use<> {
        let open = self.open_submenu == Some(index);
        let lit = open || self.nav_on(index, None);
        submenu_shell(index, label, icon, lit, cx).when(open, |d| {
            let level = self.level(1);
            let list =
                self.menu_list(level)
                    .children(
                        renderer_entries()
                            .into_iter()
                            .enumerate()
                            .map(|(row, entry)| {
                                self.renderer_item(entry, PanelTarget::Open, cx)
                                    .when(self.nav_sub(row), nav_lit)
                            }),
                    );
            d.child(Self::flyout_at(
                self.flyout_left(self.level(0)),
                self.menu_frame(level, px(200.), list),
            ))
        })
    }

    fn renderer_item(
        &self,
        entry: RendererEntry,
        target: PanelTarget,
        cx: &mut Context<Self>,
    ) -> Div {
        let id = entry.id;
        menu_row(cx.listener(move |this, _, window, cx| {
            this.picked(cx);
            this.run_renderer_panel(&id, target, window, cx);
        }))
        .child(
            svg()
                .path(catalog::RENDERERS_ICON)
                .size_3p5()
                .text_color(palette::text_muted()),
        )
        .child(entry.label)
    }

    fn kept_looks_submenu_row(
        &self,
        index: usize,
        label: &'static str,
        icon: &'static str,
        cx: &mut Context<Self>,
    ) -> impl IntoElement + use<> {
        let open = self.open_submenu == Some(index);
        let lit = open || self.nav_on(index, None);
        submenu_shell(index, label, icon, lit, cx).when(open, |d| {
            let now = settings::look_history::now();
            let level = self.level(1);
            let list = self.menu_list(level).children(
                settings::look_history::list()
                    .into_iter()
                    .enumerate()
                    .map(|(row, kept)| {
                        self.kept_look_item(kept, now, cx)
                            .when(self.nav_sub(row), nav_lit)
                    }),
            );
            d.child(Self::flyout_at(
                self.flyout_left(self.level(0)),
                self.menu_frame(level, px(240.), list),
            ))
        })
    }

    fn kept_look_item(
        &self,
        kept: settings::look_history::Kept,
        now: chrono::NaiveDateTime,
        cx: &mut Context<Self>,
    ) -> Div {
        let label = kept_look_label(kept.at, now);
        let path = kept.path;
        menu_row(cx.listener(move |this, _, _, cx| {
            this.picked(cx);
            restore_kept_look_in_front(path.clone(), cx);
        }))
        .child(
            svg()
                .path(icons::CLOCK)
                .size_3p5()
                .text_color(palette::text_muted()),
        )
        .child(label)
    }

    fn panel_windows_submenu_row(
        &self,
        index: usize,
        label: &'static str,
        icon: &'static str,
        cx: &mut Context<Self>,
    ) -> impl IntoElement + use<> {
        let open = self.open_submenu == Some(index);
        let lit = open || self.nav_on(index, None);
        submenu_shell(index, label, icon, lit, cx).when(open, |d| {
            let presets = panel_presets::saved();
            let level = self.level(1);
            let mut flyout = self.menu_list(level).child(first_section(BUILT_IN_PANELS));

            for (i, section) in catalog::menu_sections().enumerate() {
                let rows = section
                    .panels
                    .iter()
                    .enumerate()
                    .map(|(row, def)| {
                        self.panel_window_item(def, cx)
                            .when(self.nav_group(i + 1, row), nav_lit)
                    })
                    .collect::<Vec<_>>();
                flyout = match section.group {
                    None => flyout.children(rows),
                    Some((label, icon)) => {
                        flyout.child(self.panel_window_group(i + 1, label, icon, rows, cx))
                    }
                };
            }
            let plugins = plugin_panels();
            let renderers = renderer_entries();
            if !plugins.is_empty() || !renderers.is_empty() {
                flyout = flyout.child(menu_section(ADD_ON_PANELS));
            }
            if !plugins.is_empty() {
                let group = plugins_group();
                let rows = plugins
                    .into_iter()
                    .enumerate()
                    .map(|(row, panel)| {
                        self.plugin_item(panel, PanelTarget::NewWindow, cx)
                            .when(self.nav_group(group, row), nav_lit)
                    })
                    .collect();
                flyout = flyout.child(self.panel_window_group(
                    group,
                    catalog::PLUGINS_LABEL,
                    catalog::PLUGINS_ICON,
                    rows,
                    cx,
                ));
            }
            if !renderers.is_empty() {
                let group = renderers_group();
                let rows = renderers
                    .into_iter()
                    .enumerate()
                    .map(|(row, entry)| {
                        self.renderer_item(entry, PanelTarget::NewWindow, cx)
                            .when(self.nav_group(group, row), nav_lit)
                    })
                    .collect();
                flyout = flyout.child(self.panel_window_group(
                    group,
                    catalog::RENDERERS_LABEL,
                    catalog::RENDERERS_ICON,
                    rows,
                    cx,
                ));
            }
            if !presets.is_empty() {
                flyout = flyout.child(menu_section(SAVED_PANELS));
                let rows = presets
                    .into_iter()
                    .enumerate()
                    .map(|(row, preset)| {
                        self.preset_item(preset, PanelTarget::NewWindow, cx)
                            .when(self.nav_group(0, row), nav_lit)
                    })
                    .collect();
                flyout = flyout.child(self.panel_window_group(
                    0,
                    panel_presets::GROUP_LABEL,
                    panel_presets::GROUP_ICON,
                    rows,
                    cx,
                ));
            }

            d.child(Self::flyout_at(
                self.flyout_left(self.level(0)),
                self.menu_frame(level, px(180.), flyout)
                    .child(self.menu_surface_capture(level, cx)),
            ))
        })
    }

    fn panel_window_group(
        &self,
        index: usize,
        label: &'static str,
        icon: &'static str,
        rows: Vec<Div>,
        cx: &mut Context<Self>,
    ) -> impl IntoElement + use<> {
        let open = self.open_subgroup == Some(index);
        div()
            .id(("panel-window-group", index))
            .relative()
            .px(tokens::SPACE_MD)
            .py(tokens::SPACE_XS)
            .cursor_pointer()
            .when(open || self.nav_on_group(index), nav_lit)
            .hover(|d| d.bg(palette::bg_control_hover_opaque()))
            .on_mouse_move(cx.listener(move |this, ev: &MouseMoveEvent, window, cx| {
                this.point_at_group(index, ev.position, window, cx);
            }))
            .flex()
            .flex_row()
            .items_center()
            .justify_between()
            .gap(tokens::SPACE_SM)
            .child(
                div()
                    .flex()
                    .flex_row()
                    .items_center()
                    .gap(tokens::SPACE_SM)
                    .child(
                        svg()
                            .path(icon)
                            .size_3p5()
                            .text_color(palette::text_muted()),
                    )
                    .child(rox_i18n::t!(label)),
            )
            .child(
                svg()
                    .path(icons::CHEVRON_RIGHT)
                    .size_3()
                    .text_color(palette::text_muted()),
            )
            .when(open, |d| {
                let level = self.level(2);
                d.child(Self::flyout_at(
                    self.flyout_left(self.level(1)),
                    self.menu_frame(level, px(180.), self.menu_list(level).children(rows)),
                ))
            })
    }

    fn panel_window_item(&self, def: &'static PanelDef, cx: &mut Context<Self>) -> Div {
        menu_row(cx.listener(move |this, _, window, cx| {
            this.picked(cx);
            this.open_panel_window(def, window, cx);
        }))
        .child(
            svg()
                .path(def.icon)
                .size_3p5()
                .text_color(palette::text_muted()),
        )
        .child(rox_i18n::t!(def.label))
    }

    fn preset_item(&self, entry: PresetEntry, target: PanelTarget, cx: &mut Context<Self>) -> Div {
        let icon = panel_presets::icon_for(&entry.preset);
        let label = SharedString::from(entry.preset.name.clone());
        let (scope, name) = (panel_presets::save_scope(&entry.scope), entry.preset.name);
        menu_row(cx.listener(move |this, _, window, cx| {
            this.picked(cx);
            this.run_panel_preset(scope, name.clone(), target, window, cx);
        }))
        .child(
            svg()
                .path(icon)
                .size_3p5()
                .text_color(palette::text_muted()),
        )
        .child(label)
    }

    fn plugin_item(&self, panel: PluginPanel, target: PanelTarget, cx: &mut Context<Self>) -> Div {
        let (plugin, key) = (panel.plugin, panel.key);
        menu_row(cx.listener(move |this, _, window, cx| {
            this.picked(cx);
            this.run_plugin_panel(&plugin, &key, target, window, cx);
        }))
        .child(
            svg()
                .path(panel.icon)
                .size_3p5()
                .text_color(palette::text_muted()),
        )
        .child(div().flex_1().child(panel.label))
        .children(panel.trailing.map(|name| {
            div()
                .text_xs()
                .text_color(palette::text_faint())
                .child(name)
        }))
    }

    fn close_menus(&mut self, cx: &mut Context<Self>) {
        self.clear_menu_aims();
        self.menu_root = false;
        self.open_menu = None;
        self.menu_slot = None;
        self.open_submenu = None;
        self.menu_sub_slot = None;
        self.open_subgroup = None;
        self.menu_group_slot = None;
        self.reset_menu_scrolls(0);
        cx.notify();
    }

    fn picked(&mut self, cx: &mut Context<Self>) {
        self.close_menus(cx);
        self.unpin_menubar(cx);
        self.drop_menu_keys(cx);
    }

    /// A row of the collapsed button's list, whose menus open to the side.
    fn point_at_root(
        &mut self,
        index: usize,
        at: Point<Pixels>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let target = self.level(0);
        if self.open_menu == Some(index) {
            self.menu_aims[target].on_head(at);
            return;
        }
        if self.open_menu.is_some() {
            let bounds = self.menu_aims[target].measured();
            let switch = move |this: &mut Self, _: &mut Window, _: &mut Context<Self>| {
                this.show_top(Some(index));
                this.menu_aims[target].on_head(at);
            };
            if !self.menu_aims[target].crossing(at, bounds, window, cx, switch) {
                return;
            }
        }
        self.show_top(Some(index));
        self.menu_aims[target].on_head(at);
        cx.notify();
    }

    /// A row of an open menu. `entry` is the flyout it opens, if it opens one.
    fn point_at_entry(
        &mut self,
        entry: Option<usize>,
        at: Point<Pixels>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let target = self.level(1);
        if self.open_submenu == entry {
            if entry.is_some() {
                self.menu_aims[target].on_head(at);
            }
            return;
        }
        if self.open_submenu.is_some() {
            let bounds = self.menu_aims[target].measured();
            let switch = move |this: &mut Self, _: &mut Window, _: &mut Context<Self>| {
                this.open_flyout(entry);
                this.menu_aims[target].on_head(at);
            };
            if !self.menu_aims[target].crossing(at, bounds, window, cx, switch) {
                return;
            }
        }
        self.open_flyout(entry);
        self.menu_aims[target].on_head(at);
        cx.notify();
    }

    /// A group's row inside a flyout.
    fn point_at_group(
        &mut self,
        group: usize,
        at: Point<Pixels>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let target = self.level(2);
        if self.open_subgroup == Some(group) {
            self.menu_aims[target].on_head(at);
            return;
        }
        if self.open_subgroup.is_some() {
            let bounds = self.menu_aims[target].measured();
            let switch = move |this: &mut Self, _: &mut Window, _: &mut Context<Self>| {
                this.open_group(group);
                this.menu_aims[target].on_head(at);
            };
            if !self.menu_aims[target].crossing(at, bounds, window, cx, switch) {
                return;
            }
        }
        self.open_group(group);
        self.menu_aims[target].on_head(at);
        cx.notify();
    }

    fn open_group(&mut self, group: usize) {
        self.clear_menu_aims();
        self.open_subgroup = Some(group);
        self.reset_menu_scrolls(self.level(2));
        self.menu_group_slot = None;
    }

    fn clear_menu_aims(&mut self) {
        for aim in &mut self.menu_aims {
            aim.clear();
        }
    }

    fn open_flyout(&mut self, index: Option<usize>) {
        self.clear_menu_aims();
        self.open_submenu = index;
        self.reset_menu_scrolls(self.level(1));
        self.menu_sub_slot = None;
        self.open_subgroup = None;
        self.menu_group_slot = None;

        if index.is_some() {
            self.menu_layouts = rox_core::settings::layouts::all(&Settings::load())
                .into_iter()
                .map(|preset| preset.name)
                .collect();
        }
    }

    fn workspaces_submenu_row(
        &self,
        index: usize,
        label: &'static str,
        icon: &'static str,
        target: WorkspaceTarget,
        with_new: bool,
        cx: &mut Context<Self>,
    ) -> impl IntoElement + use<> {
        let open = self.open_submenu == Some(index);
        div()
            .id(("menu-entry", index))
            .relative()
            .px(tokens::SPACE_MD)
            .py(tokens::SPACE_XS)
            .cursor_pointer()
            .when(open || self.nav_on(index, None), nav_lit)
            .hover(|d| d.bg(palette::bg_control_hover_opaque()))
            .on_mouse_move(cx.listener(move |this, ev: &MouseMoveEvent, window, cx| {
                this.point_at_entry(Some(index), ev.position, window, cx);
            }))
            .flex()
            .flex_row()
            .items_center()
            .justify_between()
            .gap(tokens::SPACE_SM)
            .child(
                div()
                    .flex()
                    .flex_row()
                    .items_center()
                    .gap(tokens::SPACE_SM)
                    .child(
                        svg()
                            .path(icon)
                            .size_3p5()
                            .text_color(palette::text_muted()),
                    )
                    .child(rox_i18n::t!(label)),
            )
            .child(
                svg()
                    .path(icons::CHEVRON_RIGHT)
                    .size_3()
                    .text_color(palette::text_muted()),
            )
            .when(open, |d| {
                let mut entries = crate::workspaces::all();
                if target == WorkspaceTarget::Overwrite {
                    entries.retain(|entry| !entry.builtin);
                }
                let level = self.level(1);
                let mut flyout = self.menu_list(level);
                if with_new {
                    flyout = flyout.child(
                        self.save_new_workspace_item(cx)
                            .when(self.nav_sub(0), nav_lit),
                    );
                }
                if entries.is_empty() {
                    if !with_new {
                        flyout = flyout.child(
                            div()
                                .px(tokens::SPACE_MD)
                                .py(tokens::SPACE_XS)
                                .text_color(palette::text_muted())
                                .child(rox_i18n::t!("menu-no-workspaces")),
                        );
                    }
                } else {
                    flyout =
                        flyout.children(entries.into_iter().enumerate().map(|(row, entry)| {
                            self.workspace_item(entry.name, entry.title, entry.builtin, target, cx)
                                .when(self.nav_sub(row + usize::from(with_new)), nav_lit)
                        }));
                }
                d.child(Self::flyout_at(
                    self.flyout_left(self.level(0)),
                    self.menu_frame(level, px(180.), flyout),
                ))
            })
    }

    fn save_new_workspace_item(&self, cx: &mut Context<Self>) -> Div {
        div()
            .px(tokens::SPACE_MD)
            .py(tokens::SPACE_XS)
            .cursor_pointer()
            .hover(|d| d.bg(palette::bg_control_hover_opaque()))
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(|this, _, window, cx| {
                    this.picked(cx);
                    this.open_save_workspace_dialog(window, cx);
                }),
            )
            .flex()
            .flex_row()
            .items_center()
            .gap(tokens::SPACE_SM)
            .child(
                svg()
                    .path(icons::PLUS)
                    .size_3p5()
                    .text_color(palette::text_muted()),
            )
            .child(rox_i18n::t!("menu-new-ellipsis"))
    }

    fn workspace_item(
        &self,
        name: String,
        title: gpui::SharedString,
        builtin: bool,
        target: WorkspaceTarget,
        cx: &mut Context<Self>,
    ) -> Div {
        let label = title;
        div()
            .px(tokens::SPACE_MD)
            .py(tokens::SPACE_XS)
            .cursor_pointer()
            .hover(|d| d.bg(palette::bg_control_hover_opaque()))
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(move |this, _, _, cx| {
                    this.picked(cx);
                    this.run_workspace(name.clone(), target, cx);
                }),
            )
            .flex()
            .flex_row()
            .items_center()
            .gap(tokens::SPACE_SM)
            .child(
                svg()
                    .path(icons::GALLERY)
                    .size_3p5()
                    .text_color(palette::text_muted()),
            )
            .child(label)
            .when(builtin, |d| {
                d.child(div().flex_1().min_w(px(24.))).child(
                    div()
                        .text_xs()
                        .text_color(palette::text_muted())
                        .child(rox_i18n::t!("menu-workspace-builtin-tag")),
                )
            })
    }
}

pub(crate) fn toggle_design_mode(cx: &mut App) {
    declared::DESIGN_MODE.set(!settings::design_mode(), cx);
}

fn submenu_shell(
    index: usize,
    label: &'static str,
    icon: &'static str,
    lit: bool,
    cx: &mut Context<Workspace>,
) -> gpui::Stateful<Div> {
    div()
        .id(("menu-entry", index))
        .relative()
        .px(tokens::SPACE_MD)
        .py(tokens::SPACE_XS)
        .cursor_pointer()
        .when(lit, nav_lit)
        .hover(|d| d.bg(palette::bg_control_hover_opaque()))
        .on_mouse_move(cx.listener(move |this, ev: &MouseMoveEvent, window, cx| {
            this.point_at_entry(Some(index), ev.position, window, cx);
        }))
        .flex()
        .flex_row()
        .items_center()
        .justify_between()
        .gap(tokens::SPACE_SM)
        .child(
            div()
                .flex()
                .flex_row()
                .items_center()
                .gap(tokens::SPACE_SM)
                .child(
                    svg()
                        .path(icon)
                        .size_3p5()
                        .text_color(palette::text_muted()),
                )
                .child(rox_i18n::t!(label)),
        )
        .child(
            svg()
                .path(icons::CHEVRON_RIGHT)
                .size_3()
                .text_color(palette::text_muted()),
        )
}

pub(crate) fn dropdown_child_index(menu: &Menu, slot: NavSlot, shown: Shown) -> usize {
    let (entry, row) = slot;
    let before: usize = menu
        .entries
        .iter()
        .take(entry)
        .map(|entry| match entry {
            MenuEntry::Panels(section) if section.group.is_none() => {
                catalog::live(section).panels.len()
            }
            MenuEntry::PluginsSubmenu { .. } if !shown.plugins => 0,
            MenuEntry::RenderersSubmenu { .. } if !shown.renderers => 0,
            MenuEntry::AddonSection(_) if !shown.addons() => 0,
            MenuEntry::KeptLooksSubmenu { .. } if !shown.kept_looks => 0,
            _ => 1,
        })
        .sum();
    before + row.unwrap_or(0)
}

fn flyout_note(text: impl Into<SharedString>) -> Div {
    div()
        .px(tokens::SPACE_MD)
        .py(tokens::SPACE_XS)
        .text_color(palette::text_muted())
        .child(text.into())
}

fn menubar_chip(
    tip: panel::Tip,
    label: SharedString,
    open: impl Fn(&MouseDownEvent, &mut Window, &mut App) + 'static,
    dismiss: impl Fn(&mut App) + 'static,
) -> Stateful<Div> {
    let chip = div()
        .flex()
        .flex_row()
        .items_center()
        .gap(tokens::SPACE_XS)
        .pl(tokens::SPACE_SM)
        .pr(CHIP_CLOSE_INSET)
        .py(px(2.))
        .rounded_full()
        .bg(palette::accent())
        .text_xs()
        .text_color(palette::text_on_accent())
        .cursor_pointer()
        .hover(|d| d.bg(palette::accent_hover()))
        .on_mouse_down(MouseButton::Left, open)
        .child(label)
        .child(chip_close(None, dismiss));

    tip.apply(chip)
}

const CHIP_CLOSE_INSET: Pixels = px(4.);

fn chip_close(tip: Option<panel::Tip>, on_press: impl Fn(&mut App) + 'static) -> AnyElement {
    let ink = palette::text_on_accent();

    let close = div()
        .flex()
        .flex_none()
        .items_center()
        .p(px(3.))
        .rounded_full()
        .cursor_pointer()
        .hover(move |d| d.bg(gpui::Rgba { a: 0.2, ..ink }))
        .on_mouse_down(MouseButton::Left, move |_, _, cx: &mut App| {
            cx.stop_propagation();
            on_press(cx);
            cx.refresh_windows();
        })
        // The chip's text color doesn't reach the svg.
        .child(
            svg()
                .path(icons::CLOSE)
                .size(px(10.))
                .flex_none()
                .text_color(ink),
        );

    match tip {
        Some(tip) => tip.apply(close).into_any_element(),
        None => close.into_any_element(),
    }
}

#[derive(Default)]
pub(crate) struct AltTap {
    held_since: Option<Instant>,
    tapped_at: Option<Instant>,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) enum AltTapKind {
    None,
    Tap,
    DoubleTap,
}

impl AltTap {
    fn note(&mut self, modifiers: Modifiers, now: Instant, pointer_down: bool) -> AltTapKind {
        if modifiers.alt {
            let alone = !modifiers.control
                && !modifiers.shift
                && !modifiers.platform
                && !modifiers.function;
            if !alone || pointer_down {
                self.cancel();
            } else if self.held_since.is_none() {
                self.held_since = Some(now);
            }
            return AltTapKind::None;
        }
        let Some(held) = self.held_since.take() else {
            self.tapped_at = None;
            return AltTapKind::None;
        };
        if now.duration_since(held) > ALT_TAP_MAX {
            self.tapped_at = None;
            return AltTapKind::None;
        }
        match self.tapped_at.take() {
            Some(first) if now.duration_since(first) <= ALT_DOUBLE_TAP => AltTapKind::DoubleTap,
            _ => {
                self.tapped_at = Some(now);
                AltTapKind::Tap
            }
        }
    }

    fn cancel(&mut self) {
        self.held_since = None;
        self.tapped_at = None;
    }
}

pub(crate) fn step_menu(at: Option<usize>, delta: isize) -> Option<usize> {
    let order = bar_menus();
    let place = at.and_then(|at| order.iter().position(|&i| i == at));

    step_index(place, delta, order.len()).map(|place| order[place])
}

pub(crate) fn step_index(at: Option<usize>, delta: isize, len: usize) -> Option<usize> {
    if len == 0 {
        return None;
    }
    let Some(at) = at else {
        return Some(if delta < 0 { len - 1 } else { 0 });
    };
    Some((at as isize + delta).rem_euclid(len as isize) as usize)
}

fn mnemonics() -> Vec<Option<(std::ops::Range<usize>, char)>> {
    let mut taken: Vec<char> = Vec::new();
    MENUS
        .iter()
        .map(|menu| {
            let label = rox_i18n::t_static(menu.label);
            let hit = label.char_indices().find_map(|(at, c)| {
                let key = c.to_lowercase().next()?;
                (c.is_alphanumeric() && !taken.contains(&key)).then(|| (at..at + c.len_utf8(), key))
            });
            if let Some((_, key)) = &hit {
                taken.push(*key);
            }
            hit
        })
        .collect()
}

fn mnemonic_menu(key: &str) -> Option<usize> {
    let mut chars = key.chars();
    let pressed = chars.next().filter(|_| chars.next().is_none())?;
    mnemonics()
        .iter()
        .position(|hit| hit.as_ref().is_some_and(|(_, c)| *c == pressed))
        .filter(|&menu| menu_shows(menu))
}

fn menu_label(label: &'static str, letter: Option<std::ops::Range<usize>>) -> AnyElement {
    let text = rox_i18n::t!(label);
    match letter {
        None => text.into_any_element(),
        Some(range) => gpui::StyledText::new(text)
            .with_highlights([(
                range,
                gpui::HighlightStyle {
                    underline: Some(gpui::UnderlineStyle {
                        thickness: px(1.),
                        color: None,
                        wavy: false,
                    }),
                    ..Default::default()
                },
            )])
            .into_any_element(),
    }
}

pub(crate) fn nav_lit<T: Styled>(d: T) -> T {
    d.bg(palette::bg_control_hover_opaque())
}

fn menu_row(on_click: impl Fn(&MouseDownEvent, &mut Window, &mut App) + 'static) -> Div {
    div()
        .px(tokens::SPACE_MD)
        .py(tokens::SPACE_XS)
        .cursor_pointer()
        .hover(|d| d.bg(palette::bg_control_hover_opaque()))
        .on_mouse_down(MouseButton::Left, on_click)
        .flex()
        .flex_row()
        .items_center()
        .gap(tokens::SPACE_SM)
}

type ButtonField = fn(&mut MenubarButtons) -> &mut bool;

/// The file takes this one button only, so an edit to the others waits there for the watch.
fn flip_button(field: ButtonField, running: &mut MenubarButtons, file: &mut MenubarButtons) {
    let on = !*field(running);
    *field(running) = on;
    *field(file) = on;
}

#[cfg(test)]
mod button_tests {
    use super::*;

    #[test]
    fn a_flipped_button_leaves_the_others_in_the_file_alone() {
        let mut running = MenubarButtons::default();
        let start = running;
        let mut file = running;
        file.rescan = !start.rescan;

        for sleep in [!start.sleep, start.sleep] {
            flip_button(|b| &mut b.sleep, &mut running, &mut file);
            assert_eq!(running, MenubarButtons { sleep, ..start });
            assert_eq!(
                file,
                MenubarButtons {
                    sleep,
                    rescan: !start.rescan,
                    ..start
                }
            );
        }
    }
}

#[cfg(test)]
mod nav_tests {
    use super::*;

    #[test]
    fn every_menu_gets_a_letter_of_its_own() {
        let letters = mnemonics();
        assert_eq!(letters.len(), MENUS.len());
        let mut seen = Vec::new();
        for (menu, hit) in MENUS.iter().zip(&letters) {
            let label = rox_i18n::t_static(menu.label);
            let (range, key) = hit
                .as_ref()
                .unwrap_or_else(|| panic!("{label} ran out of free letters"));
            assert_eq!(
                label[range.clone()].to_lowercase(),
                key.to_string(),
                "{label} underlines a letter it doesn't answer to"
            );
            assert!(
                !seen.contains(key),
                "{label} took a letter already spoken for"
            );
            seen.push(*key);
        }
    }

    #[test]
    fn a_letter_opens_the_menu_it_underlines() {
        for (i, hit) in mnemonics().iter().enumerate() {
            let (_, key) = hit.as_ref().expect("every menu has a letter");
            let opens = menu_shows(i).then_some(i);
            assert_eq!(mnemonic_menu(&key.to_string()), opens);
        }
    }

    #[test]
    fn help_ends_the_bar_and_panels_sits_before_it_only_in_design_mode() {
        assert_eq!(MENUS[PANELS_MENU].label, "menu-panels");
        assert_eq!(MENUS.last().map(|menu| menu.label), Some("menu-help"));
        assert_eq!(PANELS_MENU, MENUS.len() - 2);

        let order = bar_menus();
        assert_eq!(order.last(), Some(&(MENUS.len() - 1)));

        if settings::design_mode() {
            assert_eq!(order.len(), MENUS.len());
        } else {
            assert!(!order.contains(&PANELS_MENU));
            assert_eq!(order.len(), MENUS.len() - 1);
        }

        let rest: Vec<usize> = order.into_iter().filter(|&i| i != PANELS_MENU).collect();
        let all: Vec<usize> = (0..MENUS.len()).filter(|&i| i != PANELS_MENU).collect();
        assert_eq!(rest, all);
    }

    #[test]
    fn stepping_the_bar_skips_what_it_hides() {
        let order = bar_menus();
        let last = *order.last().expect("the bar has menus");

        assert_eq!(step_menu(Some(last), 1), order.first().copied());
        assert_eq!(step_menu(None, -1), Some(last));
        for (place, &menu) in order.iter().enumerate().skip(1) {
            assert_eq!(step_menu(Some(menu), -1), Some(order[place - 1]));
        }
    }

    #[test]
    fn a_named_key_is_not_a_letter() {
        assert_eq!(mnemonic_menu("escape"), None);
        assert_eq!(mnemonic_menu("enter"), None);
    }

    #[test]
    fn new_window_from_panel_runs_built_in_then_add_ons_then_saved() {
        let groups = catalog::menu_sections().count();

        for bits in 0..8u8 {
            let shown = Shown {
                kept_looks: false,
                plugins: bits & 1 != 0,
                renderers: bits & 2 != 0,
            };
            let presets = bits & 4 != 0;
            let opened: Vec<usize> = panel_window_rows(presets, shown)
                .into_iter()
                .filter_map(|row| match row {
                    NavRow::Open(group) => Some(group),
                    NavRow::Run(_) => None,
                })
                .collect();

            let mut want: Vec<usize> = (1..=groups).collect();
            if shown.plugins {
                want.push(plugins_group());
            }
            if shown.renderers {
                want.push(renderers_group());
            }
            if presets {
                want.push(0);
            }
            assert_eq!(opened, want, "{shown:?}, presets {presets}");
        }
    }

    #[test]
    fn dropdown_children_run_with_the_rows() {
        for bits in 0..8u8 {
            let shown = Shown {
                kept_looks: bits & 1 != 0,
                plugins: bits & 2 != 0,
                renderers: bits & 4 != 0,
            };
            for (i, menu) in MENUS.iter().enumerate() {
                let mut last = None;
                for (slot, _) in menu_entry_rows(i, shown) {
                    let child = dropdown_child_index(menu, slot, shown);
                    assert!(
                        last.is_none_or(|last| child > last),
                        "{}: row {slot:?} landed on child {child} behind {last:?}",
                        menu.label
                    );
                    last = Some(child);
                }
            }
        }
    }

    #[test]
    fn stepping_wraps_at_both_ends() {
        assert_eq!(step_index(Some(2), 1, 3), Some(0));
        assert_eq!(step_index(Some(0), -1, 3), Some(2));
        assert_eq!(step_index(Some(9), 1, 3), Some(1));
    }

    #[test]
    fn stepping_onto_a_fresh_list_starts_at_the_near_end() {
        assert_eq!(step_index(None, 1, 3), Some(0));
        assert_eq!(step_index(None, -1, 3), Some(2));
        assert_eq!(step_index(None, 1, 0), None);
    }
}

#[cfg(test)]
mod alt_tap_tests {
    use super::*;

    fn alt() -> Modifiers {
        Modifiers {
            alt: true,
            ..Default::default()
        }
    }

    fn none() -> Modifiers {
        Modifiers::default()
    }

    fn tap(tracker: &mut AltTap, base: Instant, down: u64, up: u64) -> AltTapKind {
        tracker.note(alt(), base + Duration::from_millis(down), false);
        tracker.note(none(), base + Duration::from_millis(up), false)
    }

    #[test]
    fn two_quick_taps_fire() {
        let base = Instant::now();
        let mut tracker = AltTap::default();
        assert_eq!(tap(&mut tracker, base, 0, 50), AltTapKind::Tap);
        assert_eq!(tap(&mut tracker, base, 200, 250), AltTapKind::DoubleTap);
    }

    #[test]
    fn a_third_tap_starts_a_fresh_pair() {
        let base = Instant::now();
        let mut tracker = AltTap::default();
        assert_eq!(tap(&mut tracker, base, 0, 50), AltTapKind::Tap);
        assert_eq!(tap(&mut tracker, base, 100, 150), AltTapKind::DoubleTap);
        assert_eq!(tap(&mut tracker, base, 200, 250), AltTapKind::Tap);
        assert_eq!(tap(&mut tracker, base, 300, 350), AltTapKind::DoubleTap);
    }

    #[test]
    fn a_slow_second_tap_misses_the_window() {
        let base = Instant::now();
        let mut tracker = AltTap::default();
        assert_eq!(tap(&mut tracker, base, 0, 50), AltTapKind::Tap);
        assert_eq!(tap(&mut tracker, base, 900, 950), AltTapKind::Tap);
    }

    #[test]
    fn a_held_alt_is_not_a_tap() {
        let base = Instant::now();
        let mut tracker = AltTap::default();
        assert_eq!(tap(&mut tracker, base, 0, 1000), AltTapKind::None);
        assert_eq!(tap(&mut tracker, base, 1100, 1150), AltTapKind::Tap);
    }

    #[test]
    fn a_chord_is_not_a_tap() {
        let base = Instant::now();
        let mut tracker = AltTap::default();
        let chord = Modifiers {
            alt: true,
            shift: true,
            ..Default::default()
        };
        tracker.note(chord, base, false);
        assert_eq!(
            tracker.note(none(), base + Duration::from_millis(50), false),
            AltTapKind::None
        );
        assert_eq!(tap(&mut tracker, base, 100, 150), AltTapKind::Tap);
    }

    #[test]
    fn a_key_under_alt_cancels_the_run() {
        let base = Instant::now();
        let mut tracker = AltTap::default();
        assert_eq!(tap(&mut tracker, base, 0, 50), AltTapKind::Tap);
        tracker.note(alt(), base + Duration::from_millis(100), false);
        tracker.cancel();
        assert_eq!(
            tracker.note(none(), base + Duration::from_millis(150), false),
            AltTapKind::None
        );
    }

    #[test]
    fn an_alt_drag_is_not_a_tap() {
        let base = Instant::now();
        let mut tracker = AltTap::default();
        assert_eq!(tap(&mut tracker, base, 0, 50), AltTapKind::Tap);
        tracker.note(alt(), base + Duration::from_millis(100), true);
        assert_eq!(
            tracker.note(none(), base + Duration::from_millis(150), false),
            AltTapKind::None
        );
    }
}

/// Shown while rox is in the background with its visuals lowered and one of them on screen.
fn lowered_mark() -> Option<impl IntoElement> {
    use rox_core::settings::visuals;

    let fps = visuals::lowered()?;
    if !visuals::drawn_lately() {
        return None;
    }

    let tip = rox_i18n::t!("menubar-lowered-tip", fps = fps.to_string());
    Some(
        panel::Tip::keyed("menubar-lowered", tip).apply(
            div().flex_none().p(tokens::ICON_PAD).child(
                svg()
                    .path(icons::GAUGE)
                    .size(px(12.))
                    .flex_none()
                    .text_color(palette::text_muted()),
            ),
        ),
    )
}
