//! The Appearance settings page: theme, language, window chrome, transparency
//! (ADR 10), the frame, fonts, the Milkdrop and renderer backdrops and the
//! palette editor.
//!
//! The editor works on a copy of the user palette and locks while song theming
//! drives the colors. Palettes import and export as the settings map's
//! role-to-hex JSON.

use super::*;
use crate::canvas::{target, target_settings};
use crate::enable_card::EnableCard;

impl SettingsWindow {
    /// Clearing the hex field resets the role to its default.
    pub(super) fn role_edited(
        &mut self,
        index: usize,
        color: Option<Hsla>,
        picker: &Entity<ColorPickerState>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let role = &ROLES[index];
        match color {
            Some(color) => (role.set)(&mut self.base, color.to_rgb()),
            None => {
                let default = (role.get)(&self.side_anchor());
                (role.set)(&mut self.base, default);
                picker.update(cx, |picker, cx| picker.set_value(default, window, cx));
            }
        }
        palette::set(self.base, cx);
        // Debounced: a picker drag fires a change per tick.
        self.persist_palette = true;
        self.persist_appearance_soon(cx);
    }

    /// Reads the palette static, not a cached field, so it matches the Window
    /// menu toggle.
    fn set_art_theming(&mut self, on: bool, cx: &mut Context<Self>) {
        palette::set_art_theming(on, cx);
        Settings::update(move |s| s.look.bundle.appearance.art_theming = on);
        cx.notify();
    }

    /// None keeps following the OS.
    fn set_language(&mut self, language: Option<String>, cx: &mut Context<Self>) {
        settings::set_language(language.as_deref(), cx);
        self.language = language.clone();
        Settings::update(move |s| s.language = language);
        cx.notify();
    }

    /// The radio reads the settings static, so it matches the theme toggle
    /// panel.
    fn set_theme(&mut self, theme: Theme, cx: &mut Context<Self>) {
        settings::set_theme(theme, cx);
        Settings::update(move |s| s.theme = theme);
        cx.notify();
    }

    fn set_keep_theme(&mut self, on: bool, cx: &mut Context<Self>) {
        self.keep_theme = on;
        palette::set_keep_theme(on, cx);
        Settings::update(move |s| s.look.bundle.appearance.keep_theme = on);
        cx.notify();
    }

    fn side_anchor(&self) -> Palette {
        match self.editor_mode {
            palette::Mode::Dark => Palette::default(),
            palette::Mode::Light => Palette::light(),
        }
    }

    fn persist_palette_now(&self) {
        let mode = self.editor_mode;
        let map = self.base.to_map();
        Settings::update(move |s| *s.palette_map_mut(mode) = map);
    }

    /// Runs from render: every switch path, including the OS flipping under
    /// System and a workspace apply, repaints all windows.
    pub(super) fn sync_editor_side(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.editor_mode == palette::mode() {
            return;
        }
        self.editor_mode = palette::mode();
        self.base = palette::theme_palette(self.editor_mode);
        for (role, picker) in ROLES.iter().zip(&self.pickers) {
            let color = (role.get)(&self.base);
            picker.update(cx, |picker, cx| picker.set_value(color, window, cx));
        }
    }

    /// The zoom shortcuts step this value from anywhere, so catch the slider up
    /// at render.
    pub(super) fn sync_font_size(&mut self) {
        self.font_size = palette::app_font_size();
    }

    /// Reads the static, so it matches the Window menu toggle.
    fn set_hide_menubar(&mut self, on: bool, cx: &mut Context<Self>) {
        settings::set_hide_menubar(on, cx);
        Settings::update(move |s| s.look.bundle.appearance.hide_menubar = on);
        cx.notify();
    }

    fn set_reduce_motion(&mut self, choice: ReduceMotion, cx: &mut Context<Self>) {
        settings::set_reduce_motion(choice, cx);
        Settings::update(move |s| s.reduce_motion = choice);
        cx.notify();
    }

    fn set_design_mode(&mut self, on: bool, cx: &mut Context<Self>) {
        settings::set_design_mode(on, cx);
        Settings::update(move |s| s.design_mode = on);
        cx.notify();
    }

    fn set_seams(&mut self, on: bool, cx: &mut Context<Self>) {
        settings::set_seams(on, cx);
        Settings::update(move |s| s.look.bundle.appearance.seams = on);
        cx.notify();
    }

    fn set_os_decorations(&mut self, on: bool, cx: &mut Context<Self>) {
        settings::set_os_decorations(on);
        Settings::update(move |s| s.look.bundle.appearance.os_decorations = on);
        crate::workspace::apply_decorations(cx);
        cx.notify();
    }

    fn set_bare_child_windows(&mut self, on: bool, cx: &mut Context<Self>) {
        settings::set_bare_child_windows(on);
        Settings::update(move |s| s.look.bundle.appearance.bare_child_windows = on);
        crate::workspace::apply_decorations(cx);
        cx.notify();
    }

    /// The strip is decided at render, so a repaint is all it takes.
    fn set_child_titlebar(&mut self, on: bool, cx: &mut Context<Self>) {
        settings::set_child_titlebar(on);
        Settings::update(move |s| s.look.bundle.appearance.child_titlebar = on);
        crate::workspace::refresh_all_windows(cx);
        cx.notify();
    }

    /// Repaints every window, not just the workspaces: the fallback titlebar
    /// draws in child windows too.
    fn set_chrome_style(&mut self, style: ChromeStyle, cx: &mut Context<Self>) {
        settings::set_chrome_style(style);
        Settings::update(move |s| s.look.bundle.appearance.chrome_style = style);
        crate::workspace::refresh_all_windows(cx);
        cx.notify();
    }

    fn set_chrome_side(&mut self, side: ChromeSide, cx: &mut Context<Self>) {
        settings::set_chrome_side(side);
        Settings::update(move |s| s.look.bundle.appearance.chrome_side = side);
        crate::workspace::refresh_all_windows(cx);
        cx.notify();
    }

    fn set_resize_border(&mut self, on: bool, cx: &mut Context<Self>) {
        settings::set_resize_border(on);
        Settings::update(move |s| s.look.bundle.appearance.resize_border = on);
        crate::workspace::apply_resize_border(cx);
        cx.notify();
    }

    fn set_app_font(&mut self, font: Option<String>, cx: &mut Context<Self>) {
        settings::set_app_font(font.clone(), cx);
        Settings::update(move |s| s.look.bundle.appearance.app_font = font);
        cx.notify();
    }

    /// Off the UI thread: it walks the library and reads every installed font's
    /// header.
    pub(super) fn check_cjk_fonts(library: &Entity<Library>, cx: &mut Context<Self>) {
        let Some(projection) = library.read(cx).projection().cloned() else {
            return;
        };

        cx.spawn(async move |this, cx| {
            let missing = cx
                .background_executor()
                .spawn(async move {
                    let scripts = crate::cjk_fonts::library_scripts(&projection);
                    crate::cjk_fonts::fallback_missing(scripts)
                })
                .await;
            this.update(cx, |this, cx| {
                this.cjk_fonts_missing = missing;
                cx.notify();
            })
            .ok();
        })
        .detach();
    }

    fn set_font_size(&mut self, value: f32, cx: &mut Context<Self>) {
        self.font_size = value;
        palette::set_app_font_size(self.font_size, cx);
        self.persist_appearance_soon(cx);
        cx.notify();
    }

    fn set_surface(&mut self, value: f32, cx: &mut Context<Self>) {
        self.surface_opacity = value;
        self.scalars_edited(cx);
    }

    fn set_backdrop(&mut self, value: f32, cx: &mut Context<Self>) {
        self.backdrop_strength = value;
        self.scalars_edited(cx);
    }

    fn set_backdrop_windows(&mut self, on: bool, cx: &mut Context<Self>) {
        crate::workspace::set_backdrop_all_windows(on, cx);
        cx.notify();
    }

    /// Wakes every window: a parked layer renders nothing that would ask for
    /// the next frame.
    fn set_backdrop_visual_enabled(&mut self, on: bool, cx: &mut Context<Self>) {
        let mut config = settings::backdrop_visual();
        config.enabled = on;
        self.backdrop_visual_switched(config, cx);
    }

    fn set_backdrop_visual_rotation(&mut self, choice: BackdropRotation, cx: &mut Context<Self>) {
        let mut config = settings::backdrop_visual();
        choice.apply(&mut config);
        self.backdrop_visual_switched(config, cx);
    }

    fn set_backdrop_visual_locked(&mut self, on: bool, cx: &mut Context<Self>) {
        crate::backdrop_visual::set_locked(on, cx);
        cx.notify();
    }

    fn set_backdrop_visual_color(
        &mut self,
        color: settings::MilkdropColor,
        cx: &mut Context<Self>,
    ) {
        let mut config = settings::backdrop_visual();
        config.color = color;
        self.backdrop_visual_switched(config, cx);
    }

    fn set_backdrop_visual_duration(&mut self, seconds: f32, cx: &mut Context<Self>) {
        let mut config = settings::backdrop_visual();
        config.duration_secs = f64::from(seconds.round());
        self.backdrop_visual_edited(config, cx);
    }

    fn set_backdrop_visual_sensitivity(&mut self, value: f32, cx: &mut Context<Self>) {
        let mut config = settings::backdrop_visual();
        config.beat_sensitivity = value;
        self.backdrop_visual_edited(config, cx);
    }

    fn set_backdrop_visual_hard_cuts(&mut self, on: bool, cx: &mut Context<Self>) {
        let mut config = settings::backdrop_visual();
        config.hard_cuts = on;
        self.backdrop_visual_switched(config, cx);
    }

    fn set_backdrop_visual_fade(&mut self, fade: bool, cx: &mut Context<Self>) {
        let mut config = settings::backdrop_visual();
        config.fade = fade;
        self.backdrop_visual_switched(config, cx);
    }

    fn set_backdrop_visual_fade_secs(&mut self, seconds: f32, cx: &mut Context<Self>) {
        let mut config = settings::backdrop_visual();
        config.fade_secs = seconds;
        self.backdrop_visual_edited(config, cx);
    }

    fn set_backdrop_visual_fps(&mut self, fps: f32, cx: &mut Context<Self>) {
        let mut config = settings::backdrop_visual();
        config.fps = fps.round() as u32;
        self.backdrop_visual_edited(config, cx);
    }

    fn set_backdrop_visual_flip_horizontal(&mut self, on: bool, cx: &mut Context<Self>) {
        let mut config = settings::backdrop_visual();
        config.flip_horizontal = on;
        self.backdrop_visual_switched(config, cx);
    }

    fn set_backdrop_visual_flip_vertical(&mut self, on: bool, cx: &mut Context<Self>) {
        let mut config = settings::backdrop_visual();
        config.flip_vertical = on;
        self.backdrop_visual_switched(config, cx);
    }

    fn toggle_backdrop_visual_favorite(&mut self, cx: &mut Context<Self>) {
        if let Some(path) = crate::backdrop_visual::current_preset() {
            let on = !settings::is_milkdrop_favorite(&path);
            settings::set_milkdrop_favorite(&path, on);
            cx.notify();
        }
    }

    /// The live cache is the working copy, so an edit starts from whatever a
    /// workspace apply put there.
    fn backdrop_visual_switched(
        &mut self,
        config: settings::BackdropVisualConfig,
        cx: &mut Context<Self>,
    ) {
        crate::backdrop_visual::switch(config, cx);
        cx.notify();
    }

    fn set_backdrop_visual_strength(&mut self, value: f32, cx: &mut Context<Self>) {
        let mut config = settings::backdrop_visual();
        config.strength = value;
        self.backdrop_visual_edited(config, cx);
    }

    fn set_backdrop_visual_scale(&mut self, percent: f32, cx: &mut Context<Self>) {
        let mut config = settings::backdrop_visual();
        config.scale = percent / 100.0;
        self.backdrop_visual_edited(config, cx);
    }

    /// Live into the cache, file write debounced: a drag would otherwise
    /// rewrite the settings file per tick.
    fn backdrop_visual_edited(
        &mut self,
        config: settings::BackdropVisualConfig,
        cx: &mut Context<Self>,
    ) {
        settings::note_backdrop_visual(config.clone());
        crate::backdrop_visual::wake(cx);
        self.backdrop_visual_persist_gen += 1;
        let generation = self.backdrop_visual_persist_gen;
        cx.spawn(async move |this, cx| {
            cx.background_executor()
                .timer(Duration::from_millis(200))
                .await;
            let latest = this
                .update(cx, |this, _| this.backdrop_visual_persist_gen)
                .unwrap_or(generation);
            if latest == generation {
                Settings::update(move |s| crate::backdrop_visual::persist(s, config));
            }
        })
        .detach();
        cx.notify();
    }

    /// One edit of the renderer backdrop, written now.
    fn backdrop_renderer_edit(
        &mut self,
        cx: &mut Context<Self>,
        edit: impl FnOnce(&mut settings::BackdropRendererConfig),
    ) {
        let mut config = crate::backdrop_renderer::config();
        edit(&mut config);
        crate::backdrop_renderer::write(config, cx);
        cx.notify();
    }

    /// Live into the cache, the file written once a drag rests. The write
    /// takes the cache as it is then, so a switch flipped meanwhile stays.
    fn backdrop_renderer_soon(
        &mut self,
        cx: &mut Context<Self>,
        edit: impl FnOnce(&mut settings::BackdropRendererConfig),
    ) {
        let mut config = crate::backdrop_renderer::config();
        edit(&mut config);
        crate::backdrop_renderer::note(config, cx);

        self.backdrop_renderer_persist_gen += 1;
        let generation = self.backdrop_renderer_persist_gen;
        cx.spawn(async move |this, cx| {
            cx.background_executor()
                .timer(Duration::from_millis(200))
                .await;
            let latest = this
                .update(cx, |this, _| this.backdrop_renderer_persist_gen)
                .unwrap_or(generation);
            if latest == generation {
                let config = crate::backdrop_renderer::config();
                Settings::update(move |s| crate::backdrop_renderer::persist(s, config));
            }
        })
        .detach();
        cx.notify();
    }

    fn set_backdrop_renderer_enabled(&mut self, on: bool, cx: &mut Context<Self>) {
        self.backdrop_renderer_edit(cx, |config| config.enabled = on);
    }

    /// A renderer that isn't switched on raises its enable card over this
    /// window, the one the pick was made in, and only the card's Switch On
    /// approves it. One that is offers the signals it asks for.
    fn pick_backdrop_renderer(&mut self, owner: String, cx: &mut Context<Self>) {
        let card = crate::backdrop_renderer::needs_card(&owner);
        self.backdrop_renderer_edit(cx, |config| {
            crate::backdrop_renderer::choose(config, owner);
        });

        let picked = crate::backdrop_renderer::config()
            .renderer()
            .map(str::to_string);
        match (card, picked) {
            (true, _) => self.ask_backdrop_renderer_card(cx),
            (false, Some(id)) => self.offer_renderer_signals(&id),
            (false, None) => {}
        }
    }

    fn ask_backdrop_renderer_card(&mut self, cx: &mut Context<Self>) {
        let config = crate::backdrop_renderer::config();
        let Some(card) = config.renderer().and_then(EnableCard::for_renderer) else {
            return;
        };

        self.pending = Some(Pending::EnablePlugin(Box::new(card)));
        cx.notify();
    }

    fn fix_backdrop_renderer(
        &mut self,
        fix: target::Fix,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        match fix {
            target::Fix::SwitchOn => self.ask_backdrop_renderer_card(cx),
            target::Fix::Settings => self.open_page(Page::Renderers, window, cx),
            target::Fix::StartAgain => {
                crate::backdrop_renderer::start_again(cx);
                cx.notify();
            }
            target::Fix::Catalog => {
                if let Some(id) = crate::backdrop_renderer::config().renderer() {
                    crate::catalog_window::open_package(id, cx);
                }
            }
        }
    }

    fn scalars_edited(&mut self, cx: &mut Context<Self>) {
        palette::set_scalars(self.surface_opacity, self.backdrop_strength, cx);
        self.persist_appearance_soon(cx);
        cx.notify();
    }

    /// Debounced: every tick would otherwise rewrite the whole settings file,
    /// dock dumps and all.
    fn persist_appearance_soon(&mut self, cx: &mut Context<Self>) {
        self.persist_gen += 1;
        let generation = self.persist_gen;
        let (surface, backdrop, frame) = (self.surface_opacity, self.backdrop_strength, self.frame);
        let palette = self
            .persist_palette
            .then(|| (self.editor_mode, self.base.to_map()));
        cx.spawn(async move |this, cx| {
            cx.background_executor()
                .timer(Duration::from_millis(200))
                .await;
            // Only the last edit in a burst writes. The palette rereads at fire
            // time so a reset or import inside the wait isn't undone.
            let (latest, palette) = this
                .update(cx, |this, _| {
                    (
                        this.persist_gen,
                        this.persist_palette
                            .then(|| (this.editor_mode, this.base.to_map())),
                    )
                })
                .unwrap_or((generation, palette));
            if latest == generation {
                // Off the live static: the zoom shortcuts may have written it
                // during the wait.
                let font_size = palette::app_font_size();
                let slider = tokens::app_slider_look();
                Settings::update(move |s| {
                    s.look.bundle.appearance.surface_opacity = surface;
                    s.look.bundle.appearance.backdrop_strength = backdrop;
                    s.look.bundle.appearance.frame = frame;
                    s.look.bundle.appearance.slider = slider;
                    s.app_font_size = font_size;
                    if let Some((mode, palette)) = palette {
                        *s.palette_map_mut(mode) = palette;
                    }
                });
            }
        })
        .detach();
    }

    // A side of None comes off the linked strip and moves all four.

    fn set_margin(&mut self, side: Option<Side>, value: f32, cx: &mut Context<Self>) {
        self.frame.margin = self.frame.margin.edited(side, value);
        self.frame_edited(cx);
    }

    fn set_padding(&mut self, side: Option<Side>, value: f32, cx: &mut Context<Self>) {
        self.frame.padding = self.frame.padding.edited(side, value);
        self.frame_edited(cx);
    }

    fn set_rounding(&mut self, value: f32, cx: &mut Context<Self>) {
        self.frame.rounding = value;
        self.frame_edited(cx);
    }

    // The slider look reads and writes the token static, so a workspace
    // apply shows up here without a cached copy to resync.

    fn set_slider_rounding(&mut self, rounding: f32, cx: &mut Context<Self>) {
        let look = tokens::SliderLook {
            rounding,
            ..tokens::app_slider_look()
        };
        tokens::set_slider_look(look, cx);
        self.persist_appearance_soon(cx);
        cx.notify();
    }

    fn set_slider_knob(&mut self, knob: bool, cx: &mut Context<Self>) {
        let look = tokens::SliderLook {
            knob,
            ..tokens::app_slider_look()
        };
        tokens::set_slider_look(look, cx);
        Settings::update(move |s| s.look.bundle.appearance.slider = look);
        cx.notify();
    }

    fn set_border(&mut self, side: Option<Side>, value: f32, cx: &mut Context<Self>) {
        self.frame.border = self.frame.border.edited(side, value);
        self.frame_edited(cx);
    }

    // Linking flattens the sides onto the widest, so nothing on screen
    // disappears.

    fn split_margin(&mut self, split: bool, cx: &mut Context<Self>) {
        self.margin_split = split;
        if !split {
            self.frame.margin = self.frame.margin.linked();
        }
        self.frame_edited(cx);
    }

    fn split_padding(&mut self, split: bool, cx: &mut Context<Self>) {
        self.padding_split = split;
        if !split {
            self.frame.padding = self.frame.padding.linked();
        }
        self.frame_edited(cx);
    }

    fn split_border(&mut self, split: bool, cx: &mut Context<Self>) {
        self.border_split = split;
        if !split {
            self.frame.border = self.frame.border.linked();
        }
        self.frame_edited(cx);
    }

    fn frame_edited(&mut self, cx: &mut Context<Self>) {
        settings::set_app_frame(self.frame, cx);
        self.persist_appearance_soon(cx);
        cx.notify();
    }

    /// Typed values may run past the strip's top; the setters accept them.
    fn frame_row(
        &self,
        scrub: &ScrubState,
        value: f32,
        max: f32,
        apply: fn(&mut Self, f32, &mut Context<Self>),
        cx: &mut Context<Self>,
    ) -> Div {
        settings_ui::scalar(
            scrub,
            &self.value_edit,
            value,
            settings_ui::span(0., max, " px"),
            apply,
            cx,
        )
    }

    #[allow(clippy::too_many_arguments)]
    fn frame_sides_row(
        &self,
        scrub: &SidesScrub,
        value: Sides,
        split: bool,
        max: f32,
        on_split: fn(&mut Self, bool, &mut Context<Self>),
        apply: fn(&mut Self, Option<Side>, f32, &mut Context<Self>),
        cx: &mut Context<Self>,
    ) -> Div {
        settings_ui::sides_control(
            scrub,
            &self.value_edit,
            value,
            split,
            settings_ui::span(0., max, " px"),
            on_split,
            apply,
            cx,
        )
    }

    /// Persisting is the caller's: reset writes an empty map, import a full
    /// one.
    pub(super) fn apply_palette(
        &mut self,
        palette: Palette,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.base = palette;
        for (role, picker) in ROLES.iter().zip(&self.pickers) {
            let color = (role.get)(&self.base);
            picker.update(cx, |picker, cx| picker.set_value(color, window, cx));
        }
        palette::set(self.base, cx);
    }

    fn reset_palette(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.apply_palette(self.side_anchor(), window, cx);
        // Or a settling picker burst would refill the map this just emptied.
        self.persist_palette = false;
        let mode = self.editor_mode;
        Settings::update(move |s| s.palette_map_mut(mode).clear());
    }

    fn inverse_palette(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let other = match self.editor_mode {
            palette::Mode::Dark => palette::Mode::Light,
            palette::Mode::Light => palette::Mode::Dark,
        };
        self.apply_palette(palette::theme_palette(other).inverse(), window, cx);
        self.persist_palette_now();
    }

    /// Read the resolved palette before theming goes off, which retargets the
    /// tint to the base.
    fn apply_song_theme(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let themed = palette::resolved();
        self.set_art_theming(false, cx);
        self.apply_palette(themed, window, cx);
        self.persist_palette_now();
    }

    /// Unknown roles and bad values fall away; a file that isn't a map is
    /// ignored.
    fn import_palette(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let rx = rox_core::desktop::prompt_for_paths(
            cx,
            "settings appearance: import palette",
            PathPromptOptions {
                files: true,
                directories: false,
                multiple: false,
                prompt: None,
            },
        );
        cx.spawn_in(window, async move |this, cx| {
            let Ok(Ok(Some(mut paths))) = rx.await else {
                return;
            };
            let Some(path) = paths.pop() else {
                return;
            };
            let Some(map) = std::fs::read_to_string(path)
                .ok()
                .and_then(|json| serde_json::from_str::<BTreeMap<String, String>>(&json).ok())
            else {
                return;
            };
            this.update_in(cx, |this, window, cx| {
                let anchor = this.side_anchor();
                this.apply_palette(Palette::from_map_over(anchor, &map), window, cx);
                this.persist_palette_now();
            })
            .ok();
        })
        .detach();
    }

    /// The derived palette while song theming drives the colors.
    fn export_palette(&mut self, cx: &mut Context<Self>) {
        let map = if palette::art_theming() {
            palette::resolved().to_map()
        } else {
            self.base.to_map()
        };
        let home = dirs::home_dir().unwrap_or_default();
        let rx = rox_core::desktop::prompt_for_new_path(
            cx,
            "settings appearance: export palette",
            &home,
            Some("palette.json"),
        );
        cx.spawn(async move |_, _| {
            let Ok(Ok(Some(path))) = rx.await else {
                return;
            };
            if let Ok(json) = serde_json::to_string_pretty(&map) {
                std::fs::write(path, json).ok();
            }
        })
        .detach();
    }

    /// Reduce Motion's row key and switch: three ways where the platform
    /// reports a preference, On and Off where it can't, with System read as
    /// Off there.
    fn reduce_motion_control(&self, cx: &mut Context<Self>) -> (&'static str, Div) {
        let on = (
            rox_i18n::t!("settings-appearance-reduce-motion-on"),
            ReduceMotion::On,
        );
        let off = (
            rox_i18n::t!("settings-appearance-reduce-motion-off"),
            ReduceMotion::Off,
        );
        let choice = settings::reduce_motion_choice();

        if settings::SYSTEM_REPORTS_MOTION {
            let system = (
                rox_i18n::t!("settings-appearance-reduce-motion-system"),
                ReduceMotion::System,
            );
            let control =
                panel::choices_shared(&[system, on, off], choice, Self::set_reduce_motion, cx);
            return ("settings-appearance-reduce-motion", control);
        }

        let shown = if choice == ReduceMotion::On {
            ReduceMotion::On
        } else {
            ReduceMotion::Off
        };
        let control = panel::choices_shared(&[on, off], shown, Self::set_reduce_motion, cx);
        ("settings-appearance-reduce-motion-plain", control)
    }

    pub(super) fn appearance_page(
        &self,
        q: &Query,
        columns: usize,
        cx: &mut Context<Self>,
    ) -> PageBody {
        PageBody::new()
            .section(Section::new(
                q,
                icons::MENU,
                rox_i18n::t!("settings-appearance-section-interface"),
                None,
                |rows| {
                    let (motion_key, motion) = self.reduce_motion_control(cx);
                    rows.keyed(
                        "settings-language",
                        &["language", "locale", "translation"],
                        panel::language_picker(
                            "app-language",
                            self.language.clone(),
                            Self::set_language,
                            cx,
                        ),
                    )
                    .keyed(
                        "settings-appearance-design-mode",
                        &["edit", "layout", "rearrange", "lock"],
                        panel::toggle(settings::design_mode(), Self::set_design_mode, cx),
                    )
                    .keyed(
                        "settings-appearance-hide-menubar",
                        &["menu bar", "toolbar", "alt"],
                        panel::toggle(settings::hide_menubar(), Self::set_hide_menubar, cx),
                    )
                    .keyed(
                        motion_key,
                        &["animation", "motion", "accessibility", "still"],
                        motion,
                    )
                    .keyed(
                        "settings-appearance-os-decorations",
                        &["title bar", "chrome", "frameless"],
                        panel::toggle(settings::os_decorations(), Self::set_os_decorations, cx),
                    )
                    .keyed(
                        "settings-appearance-bare-child-windows",
                        &["title bar", "chrome", "frameless", "settings", "popout"],
                        panel::toggle(
                            settings::bare_child_windows(),
                            Self::set_bare_child_windows,
                            cx,
                        ),
                    )
                    .when(settings::bare_child_windows(), |rows| {
                        rows.keyed(
                            "settings-appearance-child-titlebar",
                            &["title bar", "chrome", "frameless", "close"],
                            panel::toggle(settings::child_titlebar(), Self::set_child_titlebar, cx),
                        )
                    })
                    // The stand-in titlebar only draws on Linux when the
                    // compositor refuses the OS frame, or anywhere once child
                    // windows go bare with it.
                    .when(
                        cfg!(target_os = "linux")
                            || (settings::bare_child_windows() && settings::child_titlebar()),
                        |rows| {
                            rows.keyed(
                                "settings-appearance-chrome-style",
                                &["title bar", "buttons", "close", "traffic lights"],
                                panel::choices_shared(
                                    &[
                                        (
                                            rox_i18n::t!("window-controls-style-icons"),
                                            ChromeStyle::Icons,
                                        ),
                                        (
                                            rox_i18n::t!("window-controls-traffic-lights"),
                                            ChromeStyle::Traffic,
                                        ),
                                    ],
                                    settings::chrome_style(),
                                    Self::set_chrome_style,
                                    cx,
                                ),
                            )
                            .keyed(
                                "settings-appearance-chrome-side",
                                &["title bar", "buttons", "align", "left", "right"],
                                panel::choices_shared(
                                    &[
                                        (
                                            rox_i18n::t!("settings-appearance-chrome-side-left"),
                                            ChromeSide::Left,
                                        ),
                                        (
                                            rox_i18n::t!("settings-appearance-chrome-side-right"),
                                            ChromeSide::Right,
                                        ),
                                    ],
                                    settings::chrome_side(),
                                    Self::set_chrome_side,
                                    cx,
                                ),
                            )
                        },
                    )
                    // Windows only: elsewhere the borderless window has no edge
                    // resize to take away.
                    .when(cfg!(target_os = "windows"), |rows| {
                        rows.keyed(
                            "settings-appearance-resize-border",
                            &["border", "edge", "frame", "borderless"],
                            panel::toggle(settings::resize_border(), Self::set_resize_border, cx),
                        )
                    })
                },
            ))
            .section(Section::new(
                q,
                icons::CONTRAST,
                rox_i18n::t!("settings-appearance-section-theming"),
                None,
                |rows| {
                    rows.keyed(
                        "settings-appearance-theme",
                        &["dark", "light", "mode", "appearance"],
                        panel::choices_shared(
                            &[
                                (rox_i18n::t!("settings-appearance-theme-dark"), Theme::Dark),
                                (
                                    rox_i18n::t!("settings-appearance-theme-light"),
                                    Theme::Light,
                                ),
                                (
                                    rox_i18n::t!("settings-appearance-theme-system"),
                                    Theme::System,
                                ),
                            ],
                            settings::theme(),
                            Self::set_theme,
                            cx,
                        ),
                    )
                    .keyed(
                        "settings-appearance-song-theming",
                        &["album art", "tint", "accent"],
                        panel::toggle(palette::art_theming(), Self::set_art_theming, cx),
                    )
                    .keyed(
                        "settings-appearance-keep-theme",
                        &["dark", "light", "lock", "pin"],
                        panel::toggle(self.keep_theme, Self::set_keep_theme, cx),
                    )
                },
            ))
            .section(Section::new(
                q,
                icons::ALIGN_LEFT,
                rox_i18n::t!("settings-appearance-section-typography"),
                None,
                |rows| {
                    rows.keyed(
                        "settings-appearance-font",
                        &["typeface", "family", "text"],
                        panel::font_picker(
                            "app-font",
                            settings::app_font().map(|font| font.to_string()),
                            Self::set_app_font,
                            cx,
                        ),
                    )
                    // Under the font row because that's where somebody looks,
                    // though the fix is a font package.
                    .when(self.cjk_fonts_missing, |rows| {
                        rows.custom(
                            &[
                                "cjk", "japanese", "chinese", "korean", "noto", "slow", "scroll",
                            ],
                            || {
                                panel::banner(
                                    panel::Tone::Warn,
                                    rox_i18n::t!("settings-appearance-cjk-fonts-title"),
                                    vec![rox_i18n::t!("settings-appearance-cjk-fonts-note")],
                                )
                                .into_any_element()
                            },
                        )
                    })
                    .keyed(
                        "settings-appearance-font-size",
                        &["text size", "scale", "zoom"],
                        settings_ui::scalar(
                            &self.font_size_scrub,
                            &self.value_edit,
                            self.font_size,
                            settings_ui::span(
                                palette::FONT_SIZE_MIN,
                                palette::FONT_SIZE_MAX,
                                " px",
                            )
                            .hard(),
                            Self::set_font_size,
                            cx,
                        ),
                    )
                },
            ))
            .section(Section::new(
                q,
                icons::EYE,
                rox_i18n::t!("settings-appearance-section-transparency"),
                None,
                |rows| {
                    rows.keyed(
                        "settings-appearance-surface-opacity",
                        &["transparency", "translucent", "blur"],
                        settings_ui::slider_edit(
                            &self.surface_scrub,
                            &self.value_edit,
                            self.surface_opacity,
                            Self::set_surface,
                            cx,
                        ),
                    )
                    .keyed(
                        "settings-appearance-backdrop-strength",
                        &["transparency", "opacity", "blur", "wallpaper"],
                        settings_ui::slider_edit(
                            &self.backdrop_scrub,
                            &self.value_edit,
                            self.backdrop_strength,
                            Self::set_backdrop,
                            cx,
                        ),
                    )
                    .keyed(
                        "settings-appearance-backdrop-all-windows",
                        &["transparency", "backdrop", "child windows", "everywhere"],
                        panel::toggle(
                            palette::backdrop_all_windows(),
                            Self::set_backdrop_windows,
                            cx,
                        ),
                    )
                },
            ))
            .section(self.backdrop_visual_section(q, cx))
            .section(self.backdrop_renderer_section(q, cx))
            .section(Section::new(
                q,
                icons::SQUARE_DASHED,
                rox_i18n::t!("settings-appearance-section-frame"),
                None,
                |rows| {
                    rows.keyed(
                        "settings-appearance-margin",
                        &["spacing", "gap", "outside", "sides"],
                        self.frame_sides_row(
                            &self.margin_scrub,
                            self.frame.margin,
                            self.margin_split,
                            MARGIN_MAX,
                            Self::split_margin,
                            Self::set_margin,
                            cx,
                        ),
                    )
                    .keyed(
                        "settings-appearance-padding",
                        &["spacing", "inset", "inside", "sides"],
                        self.frame_sides_row(
                            &self.padding_scrub,
                            self.frame.padding,
                            self.padding_split,
                            PADDING_MAX,
                            Self::split_padding,
                            Self::set_padding,
                            cx,
                        ),
                    )
                    .keyed(
                        "settings-appearance-rounding",
                        &["corner radius", "rounded"],
                        self.frame_row(
                            &self.rounding_scrub,
                            self.frame.rounding,
                            ROUNDING_MAX,
                            Self::set_rounding,
                            cx,
                        ),
                    )
                    .keyed(
                        "settings-appearance-border",
                        &["outline", "stroke", "edge", "sides"],
                        self.frame_sides_row(
                            &self.border_scrub,
                            self.frame.border,
                            self.border_split,
                            BORDER_MAX,
                            Self::split_border,
                            Self::set_border,
                            cx,
                        ),
                    )
                    .keyed(
                        "settings-appearance-panel-seams",
                        &["divider", "gutter", "grid lines"],
                        panel::toggle(settings::seams(), Self::set_seams, cx),
                    )
                    .keyed(
                        "settings-appearance-slider-rounding",
                        &["corner radius", "rounded", "volume", "square"],
                        self.frame_row(
                            &self.slider_rounding_scrub,
                            tokens::app_slider_look().rounding,
                            tokens::SLIDER_ROUNDING_MAX,
                            Self::set_slider_rounding,
                            cx,
                        ),
                    )
                    .keyed(
                        "settings-appearance-slider-knob",
                        &["handle", "thumb", "volume", "drag"],
                        panel::toggle(tokens::app_slider_look().knob, Self::set_slider_knob, cx),
                    )
                },
            ))
            .section(self.colors_section(q, columns, cx))
    }

    /// The folders every Milkdrop surface reads presets from: the list a
    /// Milkdrop panel's Presets page draws, here for someone who only runs
    /// the backdrop.
    fn milkdrop_folders<'a>(
        rows: settings_ui::Rows<'a>,
        cx: &mut Context<Self>,
    ) -> settings_ui::Rows<'a> {
        let label = rox_i18n::t!("milkdrop-roots");

        rows.labelled(
            &label.clone(),
            &[
                "milkdrop", "preset", "folder", "path", "pack", "add", "remove", "rescan",
                "skipped",
            ],
            || {
                let list = rox_panel_api::preset_browser::preset_folders(
                    &crate::backdrop_visual::folders_scan(cx),
                    |_: &mut Self, cx| crate::backdrop_visual::rescan(cx),
                    cx,
                );
                panel::setting_block(label, None, None, list).into_any_element()
            },
        )
    }

    /// Right after Transparency, whose backdrop strength it composites with.
    fn backdrop_visual_section(&self, q: &Query, cx: &mut Context<Self>) -> Section {
        let config = settings::backdrop_visual();
        let error = crate::backdrop_visual::error();
        let failed = crate::backdrop_visual::failed();
        let current = crate::backdrop_visual::current_preset();
        let has_current = current.is_some();
        let starred = current
            .as_deref()
            .is_some_and(settings::is_milkdrop_favorite);
        let showing: SharedString = current
            .as_deref()
            .and_then(|path| path.file_stem())
            .map(|stem| stem.to_string_lossy().into_owned().into())
            .unwrap_or_else(|| rox_i18n::t!("milkdrop-no-preset"));
        let favorites = settings::milkdrop_favorites().len();
        Section::new(
            q,
            icons::AUDIO_LINES,
            rox_i18n::t!("settings-appearance-section-milkdrop"),
            None,
            move |mut rows| {
                rows = rows.keyed(
                    "settings-appearance-milkdrop-enabled",
                    &["milkdrop", "visual", "visualizer", "background"],
                    panel::toggle(config.enabled, Self::set_backdrop_visual_enabled, cx),
                );
                // App-wide, so it stays up with the backdrop off: a Milkdrop
                // panel reads the same folders, and the picker sends its
                // Manage Folders here.
                if !config.enabled {
                    return Self::milkdrop_folders(rows, cx);
                }
                // Straight under the switch that didn't do anything.
                if let Some(error) = error {
                    rows = rows.custom(&["milkdrop", "visual", "error"], || {
                        match panel::shader::unsupported(&error) {
                            true => panel::banner(
                                panel::Tone::Bad,
                                panel::shader::no_pipeline_title(),
                                vec![panel::shader::no_pipeline_note()],
                            ),
                            false => panel::banner(
                                panel::Tone::Bad,
                                rox_i18n::t!("settings-appearance-milkdrop-error-title"),
                                vec![error.into()],
                            ),
                        }
                        .into_any_element()
                    });
                }
                rows = rows
                    // Works with nothing playing: the worker takes a load while
                    // parked.
                    .keyed(
                        "settings-appearance-milkdrop-preset",
                        &[
                            "milkdrop",
                            "preset",
                            "now showing",
                            "pick",
                            "search",
                            "choose",
                        ],
                        div()
                            .flex()
                            .flex_row()
                            .items_center()
                            .gap(tokens::SPACE_SM)
                            .child(
                                div()
                                    .min_w_0()
                                    .truncate()
                                    .text_xs()
                                    .text_color(palette::text_muted())
                                    .child(showing),
                            )
                            .child(small_button(
                                rox_i18n::t!("milkdrop-choose"),
                                icons::SEARCH,
                                false,
                                |_, _, cx| {
                                    crate::milkdrop_picker::open(
                                        Box::new(crate::backdrop_visual::BackdropHost),
                                        cx,
                                    )
                                },
                            )),
                    )
                    .custom(
                        &["milkdrop", "preset", "random", "favorite", "reveal"],
                        || {
                            div()
                                .flex()
                                .flex_row()
                                .flex_wrap()
                                .gap(tokens::SPACE_XS)
                                .child(small_button(
                                    rox_i18n::t!("milkdrop-random"),
                                    icons::SHUFFLE,
                                    false,
                                    |_, _, cx| crate::backdrop_visual::random_preset(cx),
                                ))
                                .child(small_button(
                                    rox_i18n::t!(if starred {
                                        "milkdrop-favorited"
                                    } else {
                                        "milkdrop-favorite-short"
                                    }),
                                    if starred {
                                        icons::STAR_FILLED
                                    } else {
                                        icons::STAR
                                    },
                                    !has_current,
                                    cx.listener(|this, _, _, cx| {
                                        this.toggle_backdrop_visual_favorite(cx)
                                    }),
                                ))
                                .child(small_button(
                                    rox_i18n::t!("milkdrop-reveal-short"),
                                    icons::EXTERNAL_LINK,
                                    !has_current,
                                    move |_, _, cx| {
                                        if let Some(path) = current.as_deref() {
                                            rox_core::desktop::reveal_path(
                                                cx,
                                                "settings appearance: reveal backdrop preset",
                                                path,
                                            );
                                        }
                                    },
                                ))
                                .child(small_button(
                                    rox_i18n::t!("milkdrop-open-folder"),
                                    icons::FOLDER,
                                    false,
                                    |_, _, cx| {
                                        rox_panel_api::preset_browser::open_presets_folder(cx)
                                    },
                                ))
                                .into_any_element()
                        },
                    )
                    .when_some(failed, |rows, (path, reason)| {
                        rows.custom(&["milkdrop", "preset", "failed", "error"], || {
                            panel::banner(
                                panel::Tone::Warn,
                                rox_i18n::t!(
                                    "milkdrop-preset-failed",
                                    name = rox_panel_api::preset_browser::preset_label(&path)
                                ),
                                vec![reason.into()],
                            )
                            .into_any_element()
                        })
                    });
                rows = Self::milkdrop_folders(rows, cx);
                rows = rows
                    .keyed(
                        "settings-appearance-milkdrop-locked",
                        &["milkdrop", "preset", "lock", "hold", "stay"],
                        panel::toggle(config.locked, Self::set_backdrop_visual_locked, cx),
                    )
                    .keyed(
                        "settings-appearance-milkdrop-duration",
                        &["milkdrop", "preset", "seconds", "switch", "rotation"],
                        settings_ui::scalar(
                            &self.backdrop_visual_duration_scrub,
                            &self.value_edit,
                            config.duration_secs as f32,
                            settings_ui::span(1.0, 120.0, " s").hard(),
                            Self::set_backdrop_visual_duration,
                            cx,
                        ),
                    )
                    .keyed(
                        "settings-appearance-milkdrop-rotation",
                        &[
                            "milkdrop",
                            "favorites",
                            "starred",
                            "shuffle",
                            "folder",
                            "rotation",
                        ],
                        {
                            let mut rotations: Vec<(BackdropRotation, SharedString)> = vec![
                                (BackdropRotation::All, rox_i18n::t!("milkdrop-rotation-all")),
                                (
                                    BackdropRotation::Favorites,
                                    rox_i18n::t!(
                                        "milkdrop-rotation-favorites",
                                        count = favorites.to_string()
                                    ),
                                ),
                            ];
                            rotations.extend(
                                crate::backdrop_visual::rotation_folders(cx).iter().map(
                                    |(key, label)| {
                                        (BackdropRotation::Folder(key.clone()), label.clone())
                                    },
                                ),
                            );
                            panel::picker(
                                "milkdrop-backdrop-rotation",
                                BackdropRotation::of(&config),
                                rotations,
                                false,
                                Self::set_backdrop_visual_rotation,
                                cx,
                            )
                        },
                    )
                    // Favorites with nothing starred doesn't do what it says,
                    // so say so.
                    .when(config.favorites_only && favorites == 0, |rows| {
                        rows.custom(&["milkdrop", "favorites"], || {
                            div()
                                .text_xs()
                                .text_color(palette::text_muted())
                                .child(rox_i18n::t!("milkdrop-no-favorites"))
                                .into_any_element()
                        })
                    })
                    // From here, the panel's Tuning page in its order, so the
                    // two visuals tune alike.
                    .keyed(
                        "settings-appearance-milkdrop-beat-sensitivity",
                        &["milkdrop", "beat", "sensitivity", "detect"],
                        settings_ui::scalar(
                            &self.backdrop_visual_sensitivity_scrub,
                            &self.value_edit,
                            config.beat_sensitivity,
                            settings_ui::span(0.0, 5.0, "").decimals(2).hard(),
                            Self::set_backdrop_visual_sensitivity,
                            cx,
                        ),
                    )
                    .keyed(
                        "settings-appearance-milkdrop-hard-cuts",
                        &["milkdrop", "beat", "cut", "switch"],
                        panel::toggle(config.hard_cuts, Self::set_backdrop_visual_hard_cuts, cx),
                    )
                    .keyed(
                        "settings-appearance-milkdrop-fps",
                        &["milkdrop", "visual", "frame rate", "performance", "cost"],
                        settings_ui::scalar(
                            &self.backdrop_visual_fps_scrub,
                            &self.value_edit,
                            config.fps as f32,
                            settings_ui::span(
                                settings::BACKDROP_VISUAL_FPS_MIN as f32,
                                settings::BACKDROP_VISUAL_FPS_MAX as f32,
                                " fps",
                            )
                            .hard(),
                            Self::set_backdrop_visual_fps,
                            cx,
                        ),
                    )
                    .keyed(
                        "settings-appearance-milkdrop-scale",
                        &["milkdrop", "visual", "resolution", "performance", "cost"],
                        settings_ui::scalar(
                            &self.backdrop_visual_scale_scrub,
                            &self.value_edit,
                            config.scale * 100.0,
                            settings_ui::span(10.0, 100.0, "%").hard(),
                            Self::set_backdrop_visual_scale,
                            cx,
                        ),
                    )
                    .keyed(
                        "settings-appearance-milkdrop-strength",
                        &["milkdrop", "visual", "opacity", "blend", "intensity"],
                        settings_ui::slider_edit(
                            &self.backdrop_visual_strength_scrub,
                            &self.value_edit,
                            config.strength,
                            Self::set_backdrop_visual_strength,
                            cx,
                        ),
                    )
                    .keyed(
                        "settings-appearance-milkdrop-idle",
                        &["milkdrop", "pause", "stop", "hold", "fade", "freeze"],
                        panel::choices_shared(
                            &[
                                (rox_i18n::t!("milkdrop-idle-hold"), false),
                                (rox_i18n::t!("milkdrop-idle-fade"), true),
                            ],
                            config.fade,
                            Self::set_backdrop_visual_fade,
                            cx,
                        ),
                    )
                    .when(config.fade, |rows| {
                        rows.keyed(
                            "settings-appearance-milkdrop-fade-duration",
                            &["milkdrop", "fade", "seconds", "pause", "stop"],
                            settings_ui::scalar(
                                &self.backdrop_visual_fade_scrub,
                                &self.value_edit,
                                config.fade_secs,
                                settings_ui::span(0.0, settings::BACKDROP_VISUAL_FADE_MAX, " s")
                                    .decimals(1)
                                    .hard(),
                                Self::set_backdrop_visual_fade_secs,
                                cx,
                            ),
                        )
                    })
                    .keyed(
                        "settings-appearance-milkdrop-color",
                        &["milkdrop", "light", "dark", "theme", "palette", "invert"],
                        panel::choices_shared(
                            &[
                                (
                                    rox_i18n::t!("milkdrop-color-preset"),
                                    settings::MilkdropColor::Preset,
                                ),
                                (
                                    rox_i18n::t!("milkdrop-color-theme"),
                                    settings::MilkdropColor::Theme,
                                ),
                                (
                                    rox_i18n::t!("milkdrop-color-palette"),
                                    settings::MilkdropColor::Palette,
                                ),
                                (
                                    rox_i18n::t!("milkdrop-color-cover"),
                                    settings::MilkdropColor::Cover,
                                ),
                            ],
                            config.color,
                            Self::set_backdrop_visual_color,
                            cx,
                        ),
                    )
                    .keyed(
                        "settings-appearance-milkdrop-flip-horizontal",
                        &["milkdrop", "flip", "mirror", "horizontal"],
                        panel::toggle(
                            config.flip_horizontal,
                            Self::set_backdrop_visual_flip_horizontal,
                            cx,
                        ),
                    )
                    .keyed(
                        "settings-appearance-milkdrop-flip-vertical",
                        &["milkdrop", "flip", "mirror", "vertical"],
                        panel::toggle(
                            config.flip_vertical,
                            Self::set_backdrop_visual_flip_vertical,
                            cx,
                        ),
                    );
                rows
            },
        )
    }

    /// After the Milkdrop backdrop, the other live backdrop. The picker and
    /// its empty and not-installed states are the Renderer panel's, and the
    /// renderer's own settings follow as rows, kept with the backdrop.
    fn backdrop_renderer_section(&self, q: &Query, cx: &mut Context<Self>) -> Section {
        let config = crate::backdrop_renderer::config();
        let installed = rox_services::renderers::all();

        // A saved renderer this machine doesn't have stays picked, by its id.
        let mut choices: Vec<(String, SharedString)> = target::renderer_choices(&installed)
            .into_iter()
            .map(|choice| (choice.owner.clone(), choice.shown()))
            .collect();
        let owner = config.owner.clone();
        if !choices.iter().any(|(listed, _)| *listed == owner) {
            let shown = match target::renderer_id(&owner) {
                Some(id) => rox_i18n::t!("canvas-target-not-installed", id = id),
                None => rox_i18n::t!("canvas-target-renderer-none"),
            };
            choices.insert(0, (owner.clone(), shown));
        }

        // Before any window runs a session, the gate says what one would
        // meet, so a renderer switched off reads as that straight away.
        let status = config.renderer().map(|id| {
            crate::backdrop_renderer::status(cx).unwrap_or_else(|| {
                match rox_services::renderers::refusal(id) {
                    Some(refused) => target::Status::Stopped(Some(refused)),
                    None => target::Status::Starting(None),
                }
            })
        });
        let status_row = status.map(|status| {
            let fix = target::status_fix(config.renderer(), &status)
                .map(|fix| target::fix_button(fix, Self::fix_backdrop_renderer, cx));
            // One line: a wrapped button would spill over the row below.
            div()
                .flex()
                .flex_row()
                .items_center()
                .gap(tokens::SPACE_SM)
                .child(
                    div()
                        .min_w_0()
                        .truncate()
                        .text_xs()
                        .text_color(palette::text_muted())
                        .child(crate::canvas::target::status_words(
                            config.renderer(),
                            &status,
                        )),
                )
                .children(fix.map(|fix| div().flex_shrink_0().child(fix)))
        });

        let declared = config
            .renderer()
            .and_then(|id| installed.iter().find(|renderer| renderer.id == id))
            .map(|renderer| renderer.settings.clone())
            .unwrap_or_default();
        let scrubs = &self.backdrop_renderer_scrubs;
        let mut scrub = |key: &str| {
            scrubs
                .borrow_mut()
                .entry(key.to_string())
                .or_default()
                .clone()
        };
        let setting_rows = target_settings::setting_rows(
            &declared,
            &config.settings,
            &mut scrub,
            &self.value_edit,
            |this: &mut Self, key: &str, value: serde_json::Value, cx: &mut Context<Self>| {
                this.backdrop_renderer_soon(cx, |config| {
                    config.settings = target_settings::with(&config.settings, key, value);
                });
            },
            cx,
        );

        Section::new(
            q,
            icons::MONITOR_PLAY,
            rox_i18n::t!("settings-appearance-section-renderer"),
            None,
            move |mut rows| {
                rows = rows.keyed(
                    "settings-appearance-renderer-enabled",
                    &["renderer", "visual", "background", "program", "backdrop"],
                    panel::toggle(config.enabled, Self::set_backdrop_renderer_enabled, cx),
                );
                if !config.enabled {
                    return rows;
                }

                if installed.is_empty() {
                    return rows.custom(&["renderer", "install", "program"], || {
                        div()
                            .flex()
                            .flex_row()
                            .flex_wrap()
                            .items_center()
                            .gap(tokens::SPACE_SM)
                            .child(
                                div()
                                    .text_xs()
                                    .text_color(palette::text_muted())
                                    .child(rox_i18n::t!("canvas-target-panel-none")),
                            )
                            .child(target::fix_button(
                                target::Fix::Settings,
                                Self::fix_backdrop_renderer,
                                cx,
                            ))
                            .into_any_element()
                    });
                }

                rows = rows
                    .keyed(
                        "settings-appearance-renderer-renderer",
                        &["renderer", "program", "draw", "pick"],
                        panel::picker(
                            "backdrop-renderer",
                            owner,
                            choices,
                            false,
                            Self::pick_backdrop_renderer,
                            cx,
                        ),
                    )
                    .when_some(status_row, |rows, status| {
                        rows.keyed(
                            "canvas-target-status",
                            &["renderer", "running", "stopped", "switch on", "start again"],
                            status,
                        )
                    })
                    .keyed(
                        "canvas-target-scale",
                        &["renderer", "resolution", "performance", "cost", "percent"],
                        panel::choices_shared(
                            &target_settings::scale_choices(),
                            config.scale,
                            |this: &mut Self, scale, cx| {
                                this.backdrop_renderer_edit(cx, |config| config.scale = scale)
                            },
                            cx,
                        ),
                    )
                    .keyed(
                        "settings-appearance-renderer-strength",
                        &["renderer", "opacity", "blend", "intensity"],
                        settings_ui::slider_edit(
                            &self.backdrop_renderer_strength_scrub,
                            &self.value_edit,
                            config.strength,
                            |this: &mut Self, value, cx| {
                                this.backdrop_renderer_soon(cx, |config| config.strength = value)
                            },
                            cx,
                        ),
                    )
                    .keyed(
                        "canvas-target-rests",
                        &["renderer", "pause", "music", "stop", "idle"],
                        panel::toggle(
                            config.rests,
                            |this: &mut Self, on, cx| {
                                this.backdrop_renderer_edit(cx, |config| config.rests = on)
                            },
                            cx,
                        ),
                    )
                    .keyed(
                        "settings-appearance-renderer-all-windows",
                        &["renderer", "child windows", "settings", "everywhere"],
                        panel::toggle(
                            config.all_windows,
                            |this: &mut Self, on, cx| {
                                this.backdrop_renderer_edit(cx, |config| config.all_windows = on)
                            },
                            cx,
                        ),
                    );

                setting_rows.into_iter().fold(rows, |rows, row| {
                    let title = row.title.clone();
                    rows.row_dyn(&[title.as_ref()], row.title, None, row.control)
                })
            },
        )
    }

    /// The locked swatch shows the derived color, the same one export saves.
    fn color_cell(&self, role: &Role, picker: &Entity<ColorPickerState>, locked: bool) -> Div {
        let control: AnyElement = if locked {
            div()
                .size_5()
                .rounded(tokens::RADIUS)
                .border_1()
                .border_color(palette::border())
                .bg((role.get)(&palette::resolved()))
                .opacity(0.5)
                .into_any_element()
        } else {
            // Counter-margin for the picker's 4px pad, so the live cell matches
            // the locked one's 20px.
            ColorPicker::new(picker)
                .small()
                .m(px(-4.))
                .into_any_element()
        };
        settings_ui::color_cell(control, settings_ui::role_label(role.name), false, None)
    }

    fn colors_section(&self, q: &Query, columns: usize, cx: &mut Context<Self>) -> Section {
        let locked = palette::art_theming();

        // Import, inverse and reset lock with the editor; Apply Song Theme is
        // live only while theming is on. Export always works.
        let inverse_label = match self.editor_mode {
            palette::Mode::Dark => rox_i18n::t!("settings-appearance-inverse-from-light"),
            palette::Mode::Light => rox_i18n::t!("settings-appearance-inverse-from-dark"),
        };
        let controls = div()
            .flex()
            .flex_row()
            .flex_wrap()
            .justify_end()
            .items_center()
            .gap(tokens::SPACE_XS)
            .child(small_button(
                inverse_label,
                icons::CONTRAST,
                locked,
                cx.listener(|this, _, window, cx| this.inverse_palette(window, cx)),
            ))
            .child(small_button(
                rox_i18n::t!("panel-apply-song-theme"),
                icons::DISC,
                !locked,
                cx.listener(|this, _, window, cx| this.apply_song_theme(window, cx)),
            ))
            .child(small_button(
                rox_i18n::t!("settings-appearance-palette-import"),
                icons::DOWNLOAD,
                locked,
                cx.listener(|this, _, window, cx| this.import_palette(window, cx)),
            ))
            .child(small_button(
                rox_i18n::t!("settings-appearance-palette-export"),
                icons::UPLOAD,
                false,
                cx.listener(|this, _, _, cx| this.export_palette(cx)),
            ))
            .child(small_button(
                rox_i18n::t!("panel-reset"),
                icons::REFRESH_CW,
                locked,
                cx.listener(|this, _, window, cx| this.reset_palette(window, cx)),
            ));
        Section::new(
            q,
            icons::PALETTE,
            rox_i18n::t!("settings-appearance-section-colors"),
            Some(controls.into_any_element()),
            |rows| {
                rows.custom(
                    &["palette", "accent", "swatch", "role", "import", "export"],
                    || {
                        let mut body = div().flex().flex_col().gap(tokens::SPACE_XS);
                        if locked {
                            body = body.child(
                                div()
                                    .text_xs()
                                    .text_color(palette::text_muted())
                                    .child(rox_i18n::t!("settings-appearance-colors-locked-note")),
                            );
                        }
                        body.child(settings_ui::role_grid(columns, |j| {
                            self.color_cell(&ROLES[j], &self.pickers[j], locked)
                                .into_any_element()
                        }))
                        .into_any_element()
                    },
                )
            },
        )
    }
}
