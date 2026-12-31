use super::*;
use crate::canvas::{target, target_settings};
use crate::enable_card::EnableCard;
use gpui::ScrollAnchor;
use rox_core::settings::languages::{self, Stored};
use rox_core::settings::{LibraryCount, UiScale, visuals};
use rox_design::palette::{ArtTint, HighContrast, WindowBackground};
use rox_panel_api::pace::{self, VisualRows as _};

/// What this page's sliders and swatches write once they settle, as it runs.
#[derive(Clone)]
pub(super) struct Running {
    font_size: f32,
    surface_opacity: f32,
    backdrop_strength: f32,
    frame: Frame,
    slider: tokens::SliderLook,
    window_rounding: f32,
    /// Dark, then light.
    palettes: [BTreeMap<String, String>; 2],
}

impl Running {
    fn now() -> Running {
        Running {
            font_size: palette::app_font_size(),
            surface_opacity: palette::app_surface_opacity(),
            backdrop_strength: palette::app_backdrop_strength(),
            frame: settings::app_frame(),
            slider: tokens::app_slider_look(),
            window_rounding: tokens::window_rounding(),
            palettes: [palette::Mode::Dark, palette::Mode::Light]
                .map(|mode| palette::theme_palette(mode).to_map()),
        }
    }

    /// Writes only what changed since `was`, so a hand edit to anything else stands.
    fn save(&self, was: &Running, s: &mut Settings) {
        settings::lay_changes(&mut s.app_font_size, &was.font_size, &self.font_size);

        let bundle = &mut s.look.bundle;
        let look = &mut bundle.appearance;
        settings::lay_changes(
            &mut look.surface_opacity,
            &was.surface_opacity,
            &self.surface_opacity,
        );
        settings::lay_changes(
            &mut look.backdrop_strength,
            &was.backdrop_strength,
            &self.backdrop_strength,
        );
        settings::lay_changes(&mut look.frame, &was.frame, &self.frame);
        settings::lay_changes(&mut look.slider, &was.slider, &self.slider);
        settings::lay_changes(
            &mut look.window_rounding,
            &was.window_rounding,
            &self.window_rounding,
        );

        let [dark, light] = &self.palettes;
        settings::lay_changes(&mut bundle.palette_dark, &was.palettes[0], dark);
        settings::lay_changes(&mut bundle.palette_light, &was.palettes[1], light);
    }
}

impl SettingsWindow {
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
        self.look_edit_begins();
        palette::set(self.base, cx);

        self.persist_appearance_soon(cx);
    }

    fn set_art_theming(&mut self, on: bool, cx: &mut Context<Self>) {
        declared::ART_THEMING.set(on, cx);
        cx.notify();
    }

    fn set_art_tint(&mut self, tint: ArtTint, cx: &mut Context<Self>) {
        declared::ART_TINT.set(tint, cx);
        cx.notify();
    }

    fn set_language(&mut self, language: Option<String>, cx: &mut Context<Self>) {
        settings::set_language(language.as_deref(), cx);
        self.language = language.clone();
        Settings::update(move |s| s.language = language);
        cx.notify();
    }

    /// The files kept, each with a way to remove it, the ones that didn't load included.
    fn imported_languages(
        &self,
        label: SharedString,
        stored: &[Stored],
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let rows = stored.iter().map(|held| {
            let (name, note, ink) = match &held.state {
                Ok(loaded) => (
                    format!("{} ({})", loaded.name, loaded.id),
                    rox_i18n::t!(
                        "settings-language-count",
                        done = loaded.strings as u64,
                        total = loaded.total as u64
                    ),
                    palette::text_muted(),
                ),
                Err(refusal) => (
                    held.file.clone(),
                    crate::languages::refusal_text(refusal),
                    palette::tone_bad(),
                ),
            };
            let pending = (held.file.clone(), name.clone());

            div()
                .flex()
                .flex_row()
                .items_center()
                .gap(tokens::SPACE_MD)
                .child(
                    div()
                        .flex_1()
                        .min_w_0()
                        .child(name)
                        .child(div().text_xs().text_color(ink).child(note)),
                )
                .child(
                    small_button(
                        rox_i18n::t!("settings-common-remove"),
                        icons::TRASH,
                        false,
                        cx.listener(move |this, _, _, cx| {
                            let (file, name) = pending.clone();
                            this.pending = Some(Pending::RemoveLanguage { file, name });
                            cx.notify();
                        }),
                    )
                    .keyed(SharedString::from(format!("language-remove-{}", held.file))),
                )
        });

        div()
            .flex()
            .flex_col()
            .gap(tokens::SPACE_XS)
            .child(label)
            .child(settings_ui::nested(
                div().flex().flex_col().gap(tokens::SPACE_SM).children(rows),
            ))
            .into_any_element()
    }

    fn set_theme(&mut self, theme: Theme, cx: &mut Context<Self>) {
        declared::THEME.set(theme, cx);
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

    fn persist_palette_now(&mut self) {
        self.palette_saved();
        let mode = self.editor_mode;
        let map = self.base.to_map();
        Settings::update(move |s| *s.palette_map_mut(mode) = map);
    }

    pub(super) fn sync_editor_side(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let mode = palette::mode();
        let running = palette::theme_palette(mode);
        let shown = ROLES
            .iter()
            .all(|role| (role.get)(&running) == (role.get)(&self.base));
        if self.editor_mode == mode && shown {
            return;
        }

        self.editor_mode = mode;
        self.base = running;
        for (role, picker) in ROLES.iter().zip(&self.pickers) {
            let color = (role.get)(&self.base);
            picker.update(cx, |picker, cx| picker.set_value(color, window, cx));
        }
    }

    /// Every edit here runs at once, so what runs is what to show, a hand edit to the files
    /// included.
    pub(super) fn sync_running_look(&mut self) {
        self.font_size = palette::app_font_size();
        self.surface_opacity = palette::app_surface_opacity();
        self.backdrop_strength = palette::app_backdrop_strength();
        self.keep_theme = palette::keep_theme();
        self.frame = settings::app_frame();
    }

    /// Called before an edit runs. The save writes what changed from here.
    fn look_edit_begins(&mut self) {
        self.look_was.get_or_insert_with(Running::now);
    }

    /// The palette just went to the file whole, so a save still waiting leaves it alone.
    fn palette_saved(&mut self) {
        if let Some(was) = &mut self.look_was {
            was.palettes = Running::now().palettes;
        }
    }

    fn set_reduce_motion(&mut self, choice: ReduceMotion, cx: &mut Context<Self>) {
        declared::REDUCE_MOTION.set(choice, cx);
        cx.notify();
    }

    fn set_bare_child_windows(&mut self, on: bool, cx: &mut Context<Self>) {
        settings::set_bare_child_windows(on);
        Settings::update(move |s| s.look.bundle.appearance.bare_child_windows = on);
        crate::workspace::apply_decorations(cx);
        cx.notify();
    }

    fn set_child_titlebar(&mut self, on: bool, cx: &mut Context<Self>) {
        settings::set_child_titlebar(on);
        Settings::update(move |s| s.look.bundle.appearance.child_titlebar = on);
        crate::workspace::refresh_all_windows(cx);
        cx.notify();
    }

    fn set_chrome_style(&mut self, style: ChromeStyle, cx: &mut Context<Self>) {
        declared::CHROME_STYLE.set(style, cx);
        cx.notify();
    }

    fn set_chrome_side(&mut self, side: ChromeSide, cx: &mut Context<Self>) {
        declared::CHROME_SIDE.set(side, cx);
        cx.notify();
    }

    fn toast_place_row(&self, cx: &mut Context<Self>) -> Div {
        let place = declared::TOAST_PLACE.now();
        let set = |place: ToastPlace, cx: &mut Context<Self>| {
            declared::TOAST_PLACE.set(place, cx);
            cx.notify();
        };

        div()
            .flex()
            .flex_row()
            .flex_none()
            .items_center()
            .gap(tokens::SPACE_SM)
            .child(panel::choices_shared(
                &[
                    (rox_i18n::t!("valign-top"), true),
                    (rox_i18n::t!("valign-bottom"), false),
                ],
                place.is_top(),
                move |_: &mut Self, top, cx| set(declared::TOAST_PLACE.now().at_top(top), cx),
                cx,
            ))
            .child(panel::icon_choices(
                &[
                    (icons::ALIGN_LEFT, ToastSide::Left),
                    (icons::ALIGN_CENTER, ToastSide::Center),
                    (icons::ALIGN_RIGHT, ToastSide::Right),
                ],
                place.side(),
                move |_: &mut Self, side, cx| set(declared::TOAST_PLACE.now().on_side(side), cx),
                cx,
            ))
    }

    fn set_window_background(&mut self, background: WindowBackground, cx: &mut Context<Self>) {
        declared::WINDOW_BACKGROUND.set(background, cx);
        cx.notify();
    }

    fn set_app_font(&mut self, font: Option<String>, cx: &mut Context<Self>) {
        settings::set_app_font(font.clone(), cx);
        Settings::update(move |s| s.look.bundle.appearance.app_font = font);
        cx.notify();
    }

    fn set_display_font(&mut self, font: Option<String>, cx: &mut Context<Self>) {
        settings::set_display_font(font.clone(), cx);
        Settings::update(move |s| s.look.bundle.appearance.display_font = font);
        cx.notify();
    }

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
        self.look_edit_begins();
        self.font_size = value;
        declared::APP_FONT_SIZE.apply(self.font_size, cx);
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

    fn set_backdrop_visual_colors(
        &mut self,
        colors: settings::MilkdropColors,
        cx: &mut Context<Self>,
    ) {
        let mut config = settings::backdrop_visual();
        config.tone.colors = colors;
        self.backdrop_visual_switched(config, cx);
    }

    fn set_backdrop_visual_ground(
        &mut self,
        ground: settings::MilkdropGround,
        cx: &mut Context<Self>,
    ) {
        let mut config = settings::backdrop_visual();
        config.tone.ground = ground;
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

    fn backdrop_visual_edited(
        &mut self,
        config: settings::BackdropVisualConfig,
        cx: &mut Context<Self>,
    ) {
        let was = self
            .backdrop_visual_was
            .get_or_insert_with(settings::backdrop_visual)
            .clone();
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
                this.update(cx, |this, _| this.backdrop_visual_was = None)
                    .ok();
                Settings::update(move |s| crate::backdrop_visual::persist(s, &was, &config));
            }
        })
        .detach();
        cx.notify();
    }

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

    fn backdrop_renderer_soon(
        &mut self,
        cx: &mut Context<Self>,
        edit: impl FnOnce(&mut settings::BackdropRendererConfig),
    ) {
        let mut config = crate::backdrop_renderer::config();
        let was = self
            .backdrop_renderer_was
            .get_or_insert_with(|| config.clone())
            .clone();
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
                this.update(cx, |this, _| this.backdrop_renderer_was = None)
                    .ok();
                let config = crate::backdrop_renderer::config();
                Settings::update(move |s| crate::backdrop_renderer::persist(s, was, config));
            }
        })
        .detach();
        cx.notify();
    }

    fn set_backdrop_renderer_enabled(&mut self, on: bool, cx: &mut Context<Self>) {
        self.backdrop_renderer_edit(cx, |config| config.enabled = on);
    }

    fn pick_backdrop_renderer(&mut self, owner: String, cx: &mut Context<Self>) {
        let card = crate::backdrop_renderer::needs_card(&owner);
        self.backdrop_renderer_edit(cx, |config| {
            crate::backdrop_renderer::choose(config, owner, &rox_services::renderers::all());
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
            target::Fix::Agree => {
                target::agree(&crate::backdrop_renderer::config().owner);
                cx.refresh_windows();
            }
            target::Fix::Settings => self.open_page(Page::Renderers, window, cx),
            target::Fix::StartAgain => {
                crate::backdrop_renderer::start_again(cx);
                cx.notify();
            }
            target::Fix::Addons => {
                if let Some(id) = crate::backdrop_renderer::config().renderer() {
                    crate::addons_window::open_renderer(id, cx);
                }
            }
        }
    }

    fn scalars_edited(&mut self, cx: &mut Context<Self>) {
        self.look_edit_begins();
        palette::set_scalars(self.surface_opacity, self.backdrop_strength, cx);
        self.persist_appearance_soon(cx);
        cx.notify();
    }

    fn persist_appearance_soon(&mut self, cx: &mut Context<Self>) {
        self.persist_gen += 1;
        let generation = self.persist_gen;
        let was = self.look_was.clone();
        cx.spawn(async move |this, cx| {
            cx.background_executor()
                .timer(Duration::from_millis(200))
                .await;

            let latest = this
                .update(cx, |this, _| this.persist_gen)
                .unwrap_or(generation);
            if latest == generation
                && let Some(was) = was
            {
                this.update(cx, |this, _| this.look_was = None).ok();
                let now = Running::now();
                Settings::update(move |s| now.save(&was, s));
            }
        })
        .detach();
    }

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

    fn set_window_rounding(&mut self, rounding: f32, cx: &mut Context<Self>) {
        self.look_edit_begins();
        declared::WINDOW_ROUNDING.apply(rounding, cx);
        self.persist_appearance_soon(cx);
        cx.notify();
    }

    fn set_slider_rounding(&mut self, rounding: f32, cx: &mut Context<Self>) {
        let look = tokens::SliderLook {
            rounding,
            ..tokens::app_slider_look()
        };
        self.look_edit_begins();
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
        Settings::update(move |s| s.look.bundle.appearance.slider.knob = knob);
        cx.notify();
    }

    fn set_border(&mut self, side: Option<Side>, value: f32, cx: &mut Context<Self>) {
        self.frame.border = self.frame.border.edited(side, value);
        self.frame_edited(cx);
    }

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
        self.look_edit_begins();
        settings::set_app_frame(self.frame, cx);
        self.persist_appearance_soon(cx);
        cx.notify();
    }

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

        self.palette_saved();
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

    fn apply_song_theme(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let themed = palette::resolved();
        self.set_art_theming(false, cx);
        self.apply_palette(themed, window, cx);
        self.persist_palette_now();
    }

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

    fn high_contrast_control(&self, cx: &mut Context<Self>) -> Div {
        panel::choices_shared(
            &[
                (
                    rox_i18n::t!("settings-appearance-high-contrast-off"),
                    HighContrast::Off,
                ),
                (
                    rox_i18n::t!("settings-appearance-high-contrast-controls"),
                    HighContrast::Controls,
                ),
                (
                    rox_i18n::t!("settings-appearance-high-contrast-colors"),
                    HighContrast::Colors,
                ),
                (
                    rox_i18n::t!("settings-appearance-high-contrast-both"),
                    HighContrast::Both,
                ),
            ],
            declared::HIGH_CONTRAST.now(),
            |_: &mut Self, choice, cx| {
                declared::HIGH_CONTRAST.set(choice, cx);
                cx.notify();
            },
            cx,
        )
    }

    fn ui_scale_control(&self, cx: &mut Context<Self>) -> Div {
        panel::choices_shared(
            &[
                (rox_i18n::t!("settings-appearance-ui-scale-workspace"), None),
                ("50%".into(), Some(UiScale::Half)),
                ("100%".into(), Some(UiScale::Full)),
                ("150%".into(), Some(UiScale::OneAndHalf)),
                ("200%".into(), Some(UiScale::Double)),
            ],
            declared::UI_SCALE.now(),
            |_: &mut Self, scale, cx| {
                declared::UI_SCALE.set(scale, cx);
                cx.notify();
            },
            cx,
        )
    }

    fn workspace_ui_scale_control(&self, cx: &mut Context<Self>) -> Div {
        panel::choices_shared(
            &[
                ("50%".into(), UiScale::Half),
                ("100%".into(), UiScale::Full),
                ("150%".into(), UiScale::OneAndHalf),
                ("200%".into(), UiScale::Double),
            ],
            declared::DEFAULT_UI_SCALE.now(),
            |_: &mut Self, scale, cx| {
                declared::DEFAULT_UI_SCALE.set(scale, cx);
                cx.notify();
            },
            cx,
        )
    }

    pub(super) fn appearance_page(
        &self,
        q: &Query,
        columns: usize,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> PageBody {
        let anchor = self.role_anchor(window, cx);
        let colors = self.colors_section(q, columns, anchor, cx);
        let stored = languages::stored();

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
                        &["language", "locale", "translation", "import", "ftl"],
                        panel::language_picker(
                            "app-language",
                            self.language.clone(),
                            crate::languages::picker_actions(),
                            Self::set_language,
                            cx,
                        ),
                    )
                    .when(!stored.is_empty(), |rows| {
                        let label = rox_i18n::t!("settings-language-imported-title");
                        rows.labelled(
                            &label,
                            &["language", "locale", "translation", "import", "ftl"],
                            || self.imported_languages(label.clone(), &stored, cx),
                        )
                    })
                    .toggle(&declared::DESIGN_MODE, cx)
                    .toggle(&declared::RESIZE_LOCK, cx)
                    .toggle(&declared::HIDE_MENUBAR, cx)
                    .keyed(
                        declared::LIBRARY_COUNT.label,
                        declared::LIBRARY_COUNT.search,
                        panel::choices_shared(
                            &library_counts(),
                            declared::LIBRARY_COUNT.now(),
                            |_, count, cx| declared::LIBRARY_COUNT.set(count, cx),
                            cx,
                        ),
                    )
                    .keyed(
                        declared::UI_SCALE.label,
                        declared::UI_SCALE.search,
                        self.ui_scale_control(cx),
                    )
                    .keyed(
                        declared::DEFAULT_UI_SCALE.label,
                        declared::DEFAULT_UI_SCALE.search,
                        self.workspace_ui_scale_control(cx),
                    )
                    .keyed(
                        motion_key,
                        &["animation", "motion", "accessibility", "still"],
                        motion,
                    )
                    .keyed(
                        declared::HIGH_CONTRAST.label,
                        declared::HIGH_CONTRAST.search,
                        self.high_contrast_control(cx),
                    )
                },
            ))
            .section(Section::new(
                q,
                icons::APP_WINDOW,
                rox_i18n::t!("settings-appearance-section-window"),
                None,
                |rows| {
                    rows.toggle(&declared::OS_DECORATIONS, cx)
                        .when(
                            cfg!(target_os = "linux") && !settings::os_decorations(),
                            |rows| {
                                rows.keyed(
                                    declared::WINDOW_ROUNDING.label,
                                    declared::WINDOW_ROUNDING.search,
                                    settings_ui::scalar(
                                        &self.window_rounding_scrub,
                                        &self.value_edit,
                                        tokens::window_rounding(),
                                        settings_ui::span(
                                            0.,
                                            tokens::WINDOW_ROUNDING_SLIDER,
                                            " px",
                                        )
                                        .typed_to(tokens::WINDOW_ROUNDING_MAX),
                                        Self::set_window_rounding,
                                        cx,
                                    ),
                                )
                            },
                        )
                        .keyed(
                            declared::TOAST_PLACE.label,
                            declared::TOAST_PLACE.search,
                            self.toast_place_row(cx),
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
                                panel::toggle(
                                    settings::child_titlebar(),
                                    Self::set_child_titlebar,
                                    cx,
                                ),
                            )
                        })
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
                                                rox_i18n::t!(
                                                    "settings-appearance-chrome-side-left"
                                                ),
                                                ChromeSide::Left,
                                            ),
                                            (
                                                rox_i18n::t!(
                                                    "settings-appearance-chrome-side-right"
                                                ),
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
                        .when(cfg!(target_os = "windows"), |rows| {
                            rows.toggle(&declared::RESIZE_BORDER, cx)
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
                        "settings-appearance-keep-theme",
                        &["dark", "light", "lock", "pin"],
                        panel::toggle(self.keep_theme, Self::set_keep_theme, cx),
                    )
                    .toggle(&declared::WORKSPACE_ICONS, cx)
                    .group("settings-group-album-art")
                    .keyed(
                        "settings-appearance-song-theming",
                        &["album art", "tint", "accent"],
                        panel::toggle(declared::ART_THEMING.now(), Self::set_art_theming, cx),
                    )
                    .keyed(
                        "settings-appearance-song-tint",
                        &["album art", "tint", "surfaces", "background"],
                        panel::choices_shared(
                            &[
                                (
                                    rox_i18n::t!("settings-appearance-song-tint-palette"),
                                    ArtTint::Palette,
                                ),
                                (
                                    rox_i18n::t!("settings-appearance-song-tint-surfaces"),
                                    ArtTint::Surfaces,
                                ),
                            ],
                            declared::ART_TINT.now(),
                            Self::set_art_tint,
                            cx,
                        ),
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
                            settings::app_font_choice().map(|font| font.to_string()),
                            Self::set_app_font,
                            cx,
                        ),
                    )
                    .keyed(
                        "settings-appearance-display-font",
                        &["typeface", "family", "headline", "numbers", "timelines"],
                        panel::font_picker(
                            "display-font",
                            settings::display_font_choice().map(|font| font.to_string()),
                            Self::set_display_font,
                            cx,
                        ),
                    )
                    .when(self.cjk_fonts_missing, |rows| {
                        rows.described(
                            rox_i18n::t!("settings-appearance-cjk-fonts-title").as_ref(),
                            rox_i18n::t!("settings-appearance-cjk-fonts-note").as_ref(),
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
                        declared::WINDOW_BACKGROUND.label,
                        declared::WINDOW_BACKGROUND.search,
                        panel::choices_shared(
                            &[
                                (
                                    rox_i18n::t!("settings-appearance-window-background-solid"),
                                    WindowBackground::Solid,
                                ),
                                (
                                    rox_i18n::t!("settings-appearance-window-background-clear"),
                                    WindowBackground::Clear,
                                ),
                                (
                                    rox_i18n::t!("settings-appearance-window-background-frosted"),
                                    WindowBackground::Frosted,
                                ),
                            ],
                            palette::window_background(),
                            Self::set_window_background,
                            cx,
                        ),
                    )
                    .keyed(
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
            .section(self.visuals_section(q, cx))
            .section(self.backdrop_visual_section(q, cx))
            .section(self.backdrop_renderer_section(q, cx))
            .section(Section::new(
                q,
                icons::SQUARE_DASHED,
                rox_i18n::t!("settings-appearance-section-frame"),
                None,
                |rows| {
                    rows.group("settings-group-edges")
                        .keyed(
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
                        .toggle(&declared::SEAMS, cx)
                        .group("settings-group-sliders")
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
                            panel::toggle(
                                tokens::app_slider_look().knob,
                                Self::set_slider_knob,
                                cx,
                            ),
                        )
                },
            ))
            .section(colors)
    }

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
                    cx,
                );
                let actions = rox_panel_api::preset_browser::preset_folder_actions(
                    |_: &mut Self, cx| crate::backdrop_visual::rescan(cx),
                    cx,
                );
                panel::setting_block(label, None, Some(actions.into_any_element()), list)
                    .into_any_element()
            },
        )
    }

    /// The limits every visual draws under, and a line on what's in force.
    fn visuals_section(&self, q: &Query, cx: &mut Context<Self>) -> Section {
        let limit = declared::LIMIT_FRAME_RATE.now();
        let background = declared::LOWER_IN_BACKGROUND.now();

        let max_fps = Self::rate_slider(
            &self.visuals_fps_scrub,
            &self.value_edit,
            limit,
            declared::MAX_FPS.now(),
            |fps, cx| declared::MAX_FPS.set(fps, cx),
            cx,
        );
        let behind = Self::rate_slider(
            &self.visuals_background_scrub,
            &self.value_edit,
            background,
            declared::BACKGROUND_FPS.now(),
            |fps, cx| declared::BACKGROUND_FPS.set(fps, cx),
            cx,
        );
        let limit_switch = panel::toggle(
            limit,
            |_: &mut Self, on, cx| {
                declared::LIMIT_FRAME_RATE.set(on, cx);
                cx.notify();
            },
            cx,
        );
        let background_switch = panel::toggle(
            background,
            |_: &mut Self, on, cx| {
                declared::LOWER_IN_BACKGROUND.set(on, cx);
                cx.notify();
            },
            cx,
        );
        let dense_switch = panel::toggle(
            declared::HIGH_DPI.now(),
            |_: &mut Self, on, cx| {
                declared::HIGH_DPI.set(on, cx);
                cx.notify();
            },
            cx,
        );

        let mut now = vec![match visuals::app_limit() {
            Some(fps) => rox_i18n::t!("settings-visuals-now-max", fps = fps.to_string()),
            None => rox_i18n::t!("settings-visuals-now-free"),
        }];
        let front = visuals::app_limit();
        if let Some(fps) = visuals::background_limit().filter(|b| front.is_none_or(|f| *b < f)) {
            now.push(rox_i18n::t!(
                "settings-visuals-now-background",
                fps = fps.to_string()
            ));
        }
        let seen = visuals::scale_seen();
        if seen > 1.0 {
            let scale = format!("{seen:.1}");
            now.push(match declared::HIGH_DPI.now() {
                true => rox_i18n::t!("settings-visuals-now-full", scale = scale),
                false => rox_i18n::t!("settings-visuals-now-dense", scale = scale),
            });
        }

        Section::new(
            q,
            icons::GAUGE,
            rox_i18n::t!("settings-appearance-section-visuals"),
            Some(
                div()
                    .text_xs()
                    .text_color(palette::text_muted())
                    .child(now.join(" "))
                    .into_any_element(),
            ),
            move |rows| {
                rows.keyed(
                    declared::MAX_FPS.label,
                    declared::MAX_FPS.search,
                    panel::valued(limit_switch, Some(max_fps)),
                )
                .keyed(
                    declared::BACKGROUND_FPS.label,
                    declared::BACKGROUND_FPS.search,
                    panel::valued(background_switch, Some(behind)),
                )
                .keyed(
                    declared::HIGH_DPI.label,
                    declared::HIGH_DPI.search,
                    dense_switch,
                )
            },
        )
    }

    /// A declared rate's slider, drawn whether or not its limit is on so the rows below
    /// never move. Off, it is dimmed and takes no input.
    fn rate_slider(
        scrub: &ScrubState,
        edit: &rox_panel_api::panel::ValueEdit,
        on: bool,
        rate: u32,
        set: fn(u32, &mut App),
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let span = settings_ui::span(visuals::FPS_MIN as f32, visuals::FPS_MAX as f32, " fps");
        let slider = settings_ui::scalar(
            scrub,
            edit,
            rate as f32,
            span.hard(),
            move |_: &mut Self, fps, cx| {
                if !on {
                    return;
                }
                set(
                    (fps.round() as u32).clamp(visuals::FPS_MIN, visuals::FPS_MAX),
                    cx,
                );
                cx.notify();
            },
            cx,
        );

        panel::locked_unless(on, slider)
    }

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

                if !config.enabled {
                    return Self::milkdrop_folders(rows, cx);
                }

                if let Some(error) = error {
                    rows = rows.labelled(
                        match panel::shader::unsupported(&error) {
                            true => panel::shader::no_pipeline_title(),
                            false => rox_i18n::t!("settings-appearance-milkdrop-error-title"),
                        }
                        .as_ref(),
                        &["milkdrop", "visual", "error"],
                        || {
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
                        },
                    );
                }
                rows = rows
                    .group("settings-group-presets")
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
                        rows.labelled(
                            rox_i18n::t!(
                                "milkdrop-preset-failed",
                                name = rox_panel_api::preset_browser::preset_label(&path)
                            )
                            .as_ref(),
                            &["milkdrop", "preset", "failed", "error"],
                            || {
                                panel::banner(
                                    panel::Tone::Warn,
                                    rox_i18n::t!(
                                        "milkdrop-preset-failed",
                                        name = rox_panel_api::preset_browser::preset_label(&path)
                                    ),
                                    vec![reason.into()],
                                )
                                .into_any_element()
                            },
                        )
                    });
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
                    .when(config.favorites_only && favorites == 0, |rows| {
                        rows.custom(&["milkdrop", "favorites"], || {
                            div()
                                .text_xs()
                                .text_color(palette::text_muted())
                                .child(rox_i18n::t!("milkdrop-no-favorites"))
                                .into_any_element()
                        })
                    });
                rows = Self::milkdrop_folders(rows, cx);
                rows = rows
                    .group("settings-group-beat")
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
                    .group("settings-group-performance")
                    .max_fps_row(
                        "settings-appearance-milkdrop-fps",
                        &[
                            "milkdrop",
                            "visual",
                            "frame rate",
                            "performance",
                            "cost",
                            "fps",
                        ],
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
                        Some(config.fps),
                    )
                    .scale_row(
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
                    .group("settings-group-look")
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
                        &["milkdrop", "palette", "cover", "hue"],
                        panel::choices_shared(
                            &[
                                (
                                    rox_i18n::t!("milkdrop-color-preset"),
                                    settings::MilkdropColors::Preset,
                                ),
                                (
                                    rox_i18n::t!("milkdrop-color-palette"),
                                    settings::MilkdropColors::Palette,
                                ),
                                (
                                    rox_i18n::t!("milkdrop-color-cover"),
                                    settings::MilkdropColors::Cover,
                                ),
                            ],
                            config.tone.colors,
                            Self::set_backdrop_visual_colors,
                            cx,
                        ),
                    )
                    .keyed(
                        "settings-appearance-milkdrop-ground",
                        &["milkdrop", "background", "light", "dark", "theme", "print"],
                        panel::choices_shared(
                            &[
                                (
                                    rox_i18n::t!("milkdrop-ground-theme"),
                                    settings::MilkdropGround::Theme,
                                ),
                                (
                                    rox_i18n::t!("milkdrop-ground-dark"),
                                    settings::MilkdropGround::Dark,
                                ),
                            ],
                            config.tone.ground,
                            Self::set_backdrop_visual_ground,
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

    fn backdrop_renderer_section(&self, q: &Query, cx: &mut Context<Self>) -> Section {
        let config = crate::backdrop_renderer::config();
        let installed = rox_services::renderers::all();

        let mut choices: Vec<(String, SharedString)> = target::renderer_choices(&installed)
            .into_iter()
            .map(|choice| (choice.owner.clone(), choice.shown()))
            .collect();
        let owner = config.owner.clone();
        if !choices.iter().any(|(listed, _)| *listed == owner) {
            let shown = target::absent_label(&owner);
            choices.insert(0, (owner.clone(), shown));
        }

        let status = if target::share_id(&config.owner).is_some() {
            crate::backdrop_renderer::status(cx)
        } else {
            config.renderer().map(|id| {
                crate::backdrop_renderer::status(cx).unwrap_or_else(|| {
                    match rox_services::renderers::refusal(id) {
                        Some(refused) => target::Status::Stopped(Some(refused)),
                        None => target::Status::Starting(None),
                    }
                })
            })
        };
        let status_row = status.map(|status| {
            let fix = target::status_fix(config.renderer(), &status)
                .map(|fix| target::fix_button(fix, Self::fix_backdrop_renderer, cx));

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
                    .scale_row(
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
                    .max_fps_row(
                        "panel-max-fps",
                        &["renderer", "frame rate", "fps", "performance", "cost"],
                        pace::max_fps_control(
                            &self.backdrop_renderer_fps_scrub,
                            &self.value_edit,
                            config.max_fps,
                            |this: &mut Self, fps, cx| {
                                this.backdrop_renderer_edit(cx, |config| config.max_fps = fps)
                            },
                            cx,
                        ),
                        config.max_fps,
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

                setting_rows
                    .into_iter()
                    .fold(rows, |rows, row| row.add_to(rows))
            },
        )
    }

    fn color_cell(&self, ix: usize, locked: bool, anchor: Option<ScrollAnchor>) -> AnyElement {
        let (role, picker) = (&ROLES[ix], &self.pickers[ix]);
        let marked = self.marked_roles & (1 << ix) != 0;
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
            ColorPicker::new(picker)
                .small()
                .m(px(-4.))
                .into_any_element()
        };
        let label = settings_ui::role_label(role.name);
        let cell = settings_ui::color_cell(control, label, marked, None);
        if !marked {
            return cell.into_any_element();
        }

        let first = self.marked_roles.trailing_zeros() as usize == ix;
        let anchor = anchor.filter(|_| first);
        settings_ui::marked_cell(cell, ("marked-role", ix), anchor)
    }

    /// Scrolls to the first marked role, in place of the section it's in.
    fn role_anchor(&self, window: &mut Window, cx: &mut App) -> Option<ScrollAnchor> {
        let colors = Some(rox_panel_api::picker::APP_COLORS);
        if self.marked_roles == 0 || self.landing.get() != colors {
            return None;
        }
        self.landing.set(None);

        let anchor = ScrollAnchor::for_handle(self.scroll.clone());
        anchor.scroll_to(window, cx);
        window.on_next_frame(|window, _| window.refresh());
        Some(anchor)
    }

    fn colors_section(
        &self,
        q: &Query,
        columns: usize,
        anchor: Option<ScrollAnchor>,
        cx: &mut Context<Self>,
    ) -> Section {
        let locked = palette::art_theming();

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
                            self.color_cell(j, locked, anchor.clone())
                        }))
                        .into_any_element()
                    },
                )
            },
        )
        .named(rox_panel_api::picker::APP_COLORS)
    }
}

/// What the menubar can count the library in, by name.
pub(crate) fn library_counts() -> [(SharedString, LibraryCount); 2] {
    [
        (rox_i18n::t!("order-key-tracks"), LibraryCount::Tracks),
        (rox_i18n::t!("order-key-albums"), LibraryCount::Albums),
    ]
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_save_leaves_what_the_page_didnt_change_to_the_file() {
        let was = Running {
            font_size: 16.0,
            surface_opacity: 0.6,
            backdrop_strength: 0.8,
            frame: Frame::DEFAULT,
            slider: tokens::SliderLook::DEFAULT,
            window_rounding: 0.0,
            palettes: [
                Palette::default().to_map(),
                BTreeMap::from([("accent".to_string(), "#111111".to_string())]),
            ],
        };
        let mut now = was.clone();
        now.surface_opacity = 0.7;
        now.frame.rounding = 4.0;
        now.window_rounding = 12.0;
        now.palettes[1].insert("accent".into(), "#222222".into());

        // Edited by hand while the page's save waited.
        let mut file = Settings::default();
        file.app_font_size = 20.0;
        let look = &mut file.look.bundle.appearance;
        look.backdrop_strength = 0.3;
        look.frame.margin = Sides::all(6.0);
        look.slider.knob = !was.slider.knob;
        now.save(&was, &mut file);

        let bundle = &file.look.bundle;
        let look = &bundle.appearance;
        assert_eq!((look.surface_opacity, look.frame.rounding), (0.7, 4.0));
        assert_eq!(look.window_rounding, 12.0);
        assert_eq!(bundle.palette_light["accent"], "#222222");

        assert_eq!((file.app_font_size, look.backdrop_strength), (20.0, 0.3));
        assert_eq!(look.frame.margin, Sides::all(6.0));
        assert_eq!(look.slider.knob, !was.slider.knob);
        assert!(bundle.palette_dark.is_empty());
    }
}
