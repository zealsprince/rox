use std::cell::Cell;
use std::f32::consts::TAU;
use std::path::{Path, PathBuf};
use std::rc::Rc;
use std::sync::Arc;
use std::time::Instant;

use gpui::{
    AnyElement, App, ClickEvent, Context, Corners, Div, EventEmitter, FocusHandle, Focusable,
    Image, ImageFormat, MouseButton, MouseDownEvent, ObjectFit, Pixels, RenderImage, SharedString,
    Size, Subscription, Transformation, WeakEntity, Window, canvas, div, img, prelude::*, px,
    radians, relative, svg,
};
use gpui_component::menu::{PopupMenu, PopupMenuItem};
use gpui_component::tooltip::Tooltip;
use image::Frame;
use rox_dock::{Panel, PanelEvent, TabPanel};
use rox_library::cue::{Origin, SourceId, TrackKey};
use serde::{Deserialize, Serialize};

use crate::assets::icons;
use crate::catalog::LibraryEvent;
use crate::design::{palette, tokens};
use crate::discs::{DISC_STYLES, DiscShape, bake_disc};
use crate::panel::{
    self, Align, AppState, PageBody, PanelChrome, PanelSettings, Query, ScrubState, Section,
    ValueEdit, align_rows, justify,
};
use crate::panel_settings;
use crate::selection::SelectionEvent;
use crate::source::{self, ResolvedTrack, TrackSource};

pub mod inspector;

const SPIN_RPM_MIN: f32 = 1.0;
const SPIN_RPM_MAX: f32 = 60.0;
const SPIN_RPM_DEFAULT: f32 = 10.0;

/// At 1800 rpm a 60 Hz frame turns the disc half a revolution. Past that the spin reads as
/// still or backwards.
const SPIN_RPM_TYPED_MAX: f32 = 1800.0;

const SPIN_RAMP_MAX: f32 = 10.0;
const SPIN_RAMP_DEFAULT: f32 = 2.0;

const COVER_GROUP: &str = "cover-art";

const INSPECT_BUTTON: f32 = 26.;

/// Below this on its shorter side the art keeps its corner: the button would cover a good part
/// of it, and a double-click still opens the inspector.
const INSPECT_MIN_SIDE: f32 = 96.;

fn inspect_fits(art: Size<Pixels>) -> bool {
    art.width.min(art.height) >= px(INSPECT_MIN_SIDE)
}

#[derive(Clone, Copy, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum ArtPick {
    #[default]
    Front,
    Disc,
    Back,
    Artist,
}

impl ArtPick {
    fn kind(self) -> rox_library::art::ArtKind {
        match self {
            ArtPick::Front => rox_library::art::ArtKind::Front,
            ArtPick::Disc => rox_library::art::ArtKind::Media,
            ArtPick::Back => rox_library::art::ArtKind::Back,
            ArtPick::Artist => rox_library::art::ArtKind::Artist,
        }
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum CoverFit {
    #[default]
    Letterbox,
    Crop,
    Stretch,
}

impl CoverFit {
    fn object_fit(self) -> ObjectFit {
        match self {
            CoverFit::Letterbox => ObjectFit::Contain,
            CoverFit::Crop => ObjectFit::Cover,
            CoverFit::Stretch => ObjectFit::Fill,
        }
    }
}

/// Saved layouts can hold a `stretch` bool here: true is Stretch, false is Letterbox.
impl<'de> Deserialize<'de> for CoverFit {
    fn deserialize<D: serde::Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        #[derive(Deserialize)]
        #[serde(rename_all = "lowercase")]
        enum Named {
            Letterbox,
            Crop,
            Stretch,
        }

        #[derive(Deserialize)]
        #[serde(untagged)]
        enum Raw {
            Stretch(bool),
            Named(Named),
        }

        Ok(match Raw::deserialize(deserializer)? {
            Raw::Stretch(true) | Raw::Named(Named::Stretch) => CoverFit::Stretch,
            Raw::Stretch(false) | Raw::Named(Named::Letterbox) => CoverFit::Letterbox,
            Raw::Named(Named::Crop) => CoverFit::Crop,
        })
    }
}

pub use crate::discs::DiscStyle;

#[derive(Clone, Serialize, Deserialize)]
pub struct CoverConfig {
    #[serde(flatten)]
    pub chrome: PanelChrome,
    #[serde(default)]
    pub source: TrackSource,
    #[serde(default)]
    pub art: ArtPick,
    #[serde(default)]
    pub align: Align,
    #[serde(default, alias = "stretch")]
    pub fit: CoverFit,

    #[serde(default)]
    pub spin: bool,
    #[serde(default = "default_spin_rpm")]
    pub spin_rpm: f32,

    #[serde(default = "default_spin_ramp")]
    pub spin_ramp: f32,
    #[serde(default)]
    pub disc_style: DiscStyle,
}

fn default_spin_rpm() -> f32 {
    SPIN_RPM_DEFAULT
}

fn spin_rpm_fraction(rpm: f32) -> f32 {
    (rpm - SPIN_RPM_MIN) / (SPIN_RPM_MAX - SPIN_RPM_MIN)
}

fn default_spin_ramp() -> f32 {
    SPIN_RAMP_DEFAULT
}

impl Default for CoverConfig {
    fn default() -> Self {
        CoverConfig {
            chrome: PanelChrome::default(),
            source: TrackSource::default(),
            art: ArtPick::default(),
            align: Align::default(),
            fit: CoverFit::Letterbox,
            spin: false,
            spin_rpm: SPIN_RPM_DEFAULT,
            spin_ramp: SPIN_RAMP_DEFAULT,
            disc_style: DiscStyle::Off,
        }
    }
}

pub fn builtin_presets() -> Vec<(&'static str, CoverConfig)> {
    vec![
        (
            "cover-preset-turntable",
            CoverConfig {
                align: Align::Center,
                disc_style: DiscStyle::Vinyl,
                spin: true,
                spin_rpm: 33.,
                spin_ramp: 3.,
                ..CoverConfig::default()
            },
        ),
        (
            "cover-preset-cd-player",
            CoverConfig {
                align: Align::Center,
                disc_style: DiscStyle::Cd,
                spin: true,
                spin_rpm: 45.,
                spin_ramp: 0.5,
                ..CoverConfig::default()
            },
        ),
        (
            "cover-preset-disc-scan",
            CoverConfig {
                align: Align::Center,
                art: ArtPick::Disc,
                spin: true,
                spin_rpm: 20.,
                ..CoverConfig::default()
            },
        ),
        (
            "cover-preset-preview",
            CoverConfig {
                source: TrackSource::Selected,
                align: Align::Center,
                ..CoverConfig::default()
            },
        ),
    ]
}

#[derive(Clone)]
enum Slide {
    Blank,
    Empty,
    Disc,
    Radio,
    /// The handle belongs to the shared art entity, so this panel must never drop its decode.
    Live(Arc<Image>, f32),
    Art(Arc<Image>, f32, Option<Arc<RenderImage>>),
}

impl Slide {
    fn same(&self, other: &Slide) -> bool {
        match (self, other) {
            (Slide::Blank, Slide::Blank)
            | (Slide::Empty, Slide::Empty)
            | (Slide::Disc, Slide::Disc)
            | (Slide::Radio, Slide::Radio) => true,
            (Slide::Live(a, _), Slide::Live(b, _)) => a.id() == b.id(),
            (Slide::Art(a, _, base_a), Slide::Art(b, _, base_b)) => {
                a.id() == b.id()
                    && match (base_a, base_b) {
                        (Some(a), Some(b)) => Arc::ptr_eq(a, b),
                        (None, None) => true,
                        _ => false,
                    }
            }
            _ => false,
        }
    }

    fn inspectable(&self) -> bool {
        matches!(self, Slide::Art(..) | Slide::Live(..))
    }

    fn disc_base(&self) -> Option<&Arc<RenderImage>> {
        match self {
            Slide::Art(_, _, Some(base)) => Some(base),
            _ => None,
        }
    }
}

type LoadedArt = Option<(Arc<Image>, f32, Option<Arc<RenderImage>>)>;

fn decode_art(bytes: Vec<u8>, mime: &str, disc: Option<DiscShape>) -> LoadedArt {
    let format = ImageFormat::from_mime_type(mime)?;

    let ratio = image::ImageReader::new(std::io::Cursor::new(&bytes))
        .with_guessed_format()
        .ok()
        .and_then(|reader| reader.into_dimensions().ok())
        .map_or(1.0, |(w, h)| w as f32 / h.max(1) as f32);
    let base = disc
        .and_then(|shape| bake_disc(&bytes, shape))
        .map(|disc| Arc::new(RenderImage::new(vec![Frame::new(disc)])));

    Some((Arc::new(Image::from_bytes(format, bytes)), ratio, base))
}

pub struct CoverArtPanel {
    state: AppState,
    config: CoverConfig,
    art: Option<(PathBuf, LoadedArt)>,
    pending: Option<PathBuf>,
    live_ratio: Option<(u64, f32)>,
    resolved: ResolvedTrack,
    generation: u64,
    from: Slide,
    to: Slide,
    fade_at: Instant,
    angle: f32,
    velocity: f32,
    spin_tick: Instant,
    /// The art's box as last laid out, which decides whether it has room for the inspect button.
    art_size: Rc<Cell<Option<Size<Pixels>>>>,
    rpm_scrub: ScrubState,
    ramp_scrub: ScrubState,
    value_edit: ValueEdit,
    focus: FocusHandle,
    tab_panel: Option<WeakEntity<TabPanel>>,
    _player_changed: Subscription,
    _selection_changed: Subscription,
    _library_changed: Subscription,
    _retire_on_drop: Subscription,
}

impl CoverArtPanel {
    pub fn new(state: AppState, config: CoverConfig, cx: &mut Context<Self>) -> Self {
        let _player_changed = crate::player::observe_view(&state.player, cx);
        let _selection_changed = cx.subscribe(
            &state.selection,
            |this: &mut Self, _, _: &SelectionEvent, cx| {
                this.resolved.invalidate();
                cx.notify();
            },
        );
        let _library_changed = cx.subscribe(
            &state.library,
            |this: &mut Self, _, event: &LibraryEvent, cx| {
                if !matches!(event, LibraryEvent::Updated) {
                    return;
                }
                this.resolved.invalidate();
                this.art = None;
                cx.notify();
            },
        );

        let panel_id = cx.entity().entity_id();
        let _retire_on_drop = cx.on_release(move |this, cx| {
            panel::shader::forget_content_shape(panel_id);
            for slide in [
                std::mem::replace(&mut this.from, Slide::Blank),
                std::mem::replace(&mut this.to, Slide::Blank),
            ] {
                if let Slide::Art(image, _, disc) = slide {
                    image.remove_asset(cx);

                    if let Some(disc) = disc {
                        cx.drop_image(disc, None);
                    }
                }
            }
        });
        CoverArtPanel {
            state,
            config,
            art: None,
            pending: None,
            live_ratio: None,
            resolved: ResolvedTrack::default(),
            generation: 0,
            from: Slide::Blank,
            to: Slide::Blank,
            fade_at: Instant::now() - std::time::Duration::from_secs_f32(tokens::EASE_SECS),
            angle: 0.0,
            velocity: 0.0,
            spin_tick: Instant::now(),
            art_size: Rc::default(),
            rpm_scrub: ScrubState::default(),
            ramp_scrub: ScrubState::default(),
            value_edit: ValueEdit::default(),
            focus: cx.focus_handle().tab_stop(true),
            tab_panel: None,
            _player_changed,
            _selection_changed,
            _library_changed,
            _retire_on_drop,
        }
    }

    fn on_air(&self, key: &TrackKey, cx: &App) -> bool {
        let Some(now) = self.state.player.read(cx).now_playing() else {
            return false;
        };

        !key.is_local() && now.live && now.key == *key
    }

    fn live_ratio(&mut self, image: &Arc<Image>) -> f32 {
        if let Some((id, ratio)) = self.live_ratio
            && id == image.id()
        {
            return ratio;
        }

        let ratio = image::ImageReader::new(std::io::Cursor::new(&image.bytes))
            .with_guessed_format()
            .ok()
            .and_then(|reader| reader.into_dimensions().ok())
            .map_or(1.0, |(w, h)| w as f32 / h.max(1) as f32);
        self.live_ratio = Some((image.id(), ratio));
        ratio
    }

    fn ensure_art(&mut self, path: &Path, source: Option<SourceId>, cx: &mut Context<Self>) {
        if self.art.as_ref().map(|(p, _)| p.as_path()) == Some(path)
            || self.pending.as_deref() == Some(path)
        {
            return;
        }
        self.pending = Some(path.to_path_buf());
        self.generation += 1;
        let generation = self.generation;
        let path = path.to_path_buf();
        let kind = self.config.art.kind();
        let disc = self.disc_mode();
        let remote = source.is_some();
        // A sent copy shows the stored thumbnail and leaves the full cover to the panel it was
        // sent from, so a source is never asked twice.
        let source = source.filter(|_| !rox_panel_api::share::mirrored(cx.entity_id()));
        let thumbs = remote
            .then(|| self.state.thumbs.read(cx).store_conn())
            .flatten();
        cx.spawn(async move |this, cx| {
            let loaded = cx
                .background_executor()
                .spawn({
                    let path = path.clone();
                    async move {
                        let art = match thumbs {
                            Some(thumbs) => {
                                rox_services::sources::art(&thumbs, &path.to_string_lossy())
                                    .map(|bytes| (bytes, "image/jpeg".to_string()))
                            }
                            None if remote => None,
                            None => rox_library::art::cover_art_of(&path, kind),
                        };
                        art.and_then(|(bytes, mime)| decode_art(bytes, &mime, disc))
                    }
                })
                .await;
            let landed = this
                .update(cx, |this, cx| {
                    if this.generation != generation {
                        return false;
                    }
                    this.pending = None;
                    this.art = Some((path.clone(), loaded));
                    cx.notify();
                    true
                })
                .unwrap_or(false);

            let Some(source) = source.filter(|_| landed) else {
                return;
            };

            let full = cx
                .background_executor()
                .spawn({
                    let path = path.clone();
                    async move {
                        let bytes =
                            rox_services::sources::full_cover(&source, &path.to_string_lossy())?;
                        let mime = image::guess_format(&bytes).ok()?.to_mime_type();
                        decode_art(bytes, mime, disc)
                    }
                })
                .await;
            let Some(full) = full else {
                return;
            };
            this.update(cx, |this, cx| {
                if this.generation != generation {
                    return;
                }
                this.art = Some((path, Some(full)));
                cx.notify();
            })
            .ok();
        })
        .detach();
    }

    /// A stand-in slide holds no image, so it opens nothing.
    fn inspect(&mut self, cx: &mut Context<Self>) {
        let image = match &self.to {
            Slide::Art(image, ..) | Slide::Live(image, _) => image.clone(),
            Slide::Blank | Slide::Empty | Slide::Disc | Slide::Radio => return,
        };

        let track = match (&self.to, &self.art) {
            (Slide::Art(..), Some((path, _))) => self
                .resolved
                .get(self.config.source, &self.state, cx)
                .filter(|key| key.is_local() && key.path == *path)
                .map(|key| key.path),
            _ => None,
        };
        let player = self.state.player.entity_id();
        cx.defer(move |cx| inspector::open(player, image, track, cx));
    }

    fn retarget(&mut self, slide: Slide, cx: &mut App) {
        if self.to.same(&slide) {
            return;
        }
        let abandoned =
            if rox_core::settings::motion_progress(self.fade_at, tokens::EASE_SECS) >= 1.0 {
                std::mem::replace(&mut self.from, self.to.clone())
            } else {
                self.to.clone()
            };
        self.to = slide;
        self.fade_at = Instant::now();
        self.retire(abandoned, cx);
    }

    /// gpui's asset cache never evicts, so without this each album played pins a full-size bitmap.
    fn retire(&self, slide: Slide, cx: &mut App) {
        let Slide::Art(image, _, disc) = slide else {
            return;
        };

        if let Some(disc) = disc {
            let showing =
                |s: &Slide| matches!(s, Slide::Art(_, _, Some(d)) if Arc::ptr_eq(d, &disc));
            if !showing(&self.from) && !showing(&self.to) {
                cx.drop_image(disc, None);
            }
        }
        let id = image.id();
        let showing = |s: &Slide| matches!(s, Slide::Art(img, ..) if img.id() == id);
        if showing(&self.from) || showing(&self.to) {
            return;
        }
        image.remove_asset(cx);
    }

    fn set_art(&mut self, art: ArtPick, cx: &mut Context<Self>) {
        if self.config.art == art {
            return;
        }
        self.config.art = art;
        self.reload_art(cx);
    }

    fn reload_art(&mut self, cx: &mut Context<Self>) {
        self.art = None;
        self.pending = None;
        self.generation += 1;
        cx.notify();
    }

    fn disc_mode(&self) -> Option<DiscShape> {
        match self.config.disc_style {
            DiscStyle::Cd => Some(DiscShape::Cd),
            DiscStyle::Vinyl => Some(DiscShape::Vinyl),
            DiscStyle::Off if self.config.spin && self.config.art == ArtPick::Disc => {
                Some(DiscShape::Crop)
            }
            DiscStyle::Off => None,
        }
    }

    fn set_disc_style(&mut self, style: DiscStyle, cx: &mut Context<Self>) {
        self.edit_disc_config(|config| config.disc_style = style, cx);
    }

    fn set_spin(&mut self, on: bool, cx: &mut Context<Self>) {
        self.edit_disc_config(|config| config.spin = on, cx);
        if !on {
            self.angle = 0.0;
            self.velocity = 0.0;
        }
    }

    fn edit_disc_config(&mut self, edit: impl FnOnce(&mut CoverConfig), cx: &mut Context<Self>) {
        let before = self.disc_mode();
        edit(&mut self.config);
        if self.disc_mode() != before {
            self.reload_art(cx);
        }
        cx.notify();
    }

    fn art_picks() -> [(SharedString, ArtPick); 4] {
        [
            (rox_i18n::t!("cover-art-front"), ArtPick::Front),
            (rox_i18n::t!("cover-art-disc"), ArtPick::Disc),
            (rox_i18n::t!("cover-art-back"), ArtPick::Back),
            (rox_i18n::t!("head-piece-artist"), ArtPick::Artist),
        ]
    }

    fn fit_picks() -> [(SharedString, CoverFit); 3] {
        [
            (rox_i18n::t!("cover-fit-letterbox"), CoverFit::Letterbox),
            (rox_i18n::t!("cover-fit-crop"), CoverFit::Crop),
            (rox_i18n::t!("cover-fit-stretch"), CoverFit::Stretch),
        ]
    }

    fn set_fit(&mut self, fit: CoverFit, cx: &mut Context<Self>) {
        self.config.fit = fit;
        cx.notify();
    }

    fn config_menu(
        &self,
        menu: PopupMenu,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> PopupMenu {
        let menu = source::source_flyout(
            menu,
            |this: &Self| this.config.source,
            &cx.entity(),
            |this, source, cx| {
                this.config.source = source;
                cx.notify();
            },
            window,
            cx,
        );
        let panel = cx.entity();
        let submenu = PopupMenu::build(window, cx, move |submenu, _, cx| {
            panel::follow_panel(&panel, cx);
            let mut submenu = submenu.check_side(gpui_component::Side::Right);
            for (label, pick) in Self::art_picks() {
                submenu = submenu.item(panel::check_row(
                    label,
                    None,
                    move |this: &Self| this.config.art == pick,
                    move |this, cx| this.set_art(pick, cx),
                    &panel,
                ));
            }
            submenu
        });
        let menu = menu.item(PopupMenuItem::submenu(
            rox_i18n::t!("cover-artwork"),
            submenu,
        ));
        let panel = cx.entity();
        let submenu = PopupMenu::build(window, cx, move |submenu, _, cx| {
            panel::follow_panel(&panel, cx);
            let mut submenu = submenu.check_side(gpui_component::Side::Right);
            for (label, style) in DISC_STYLES {
                submenu = submenu.item(panel::check_row(
                    rox_i18n::t!(label),
                    None,
                    move |this: &Self| this.config.disc_style == style,
                    move |this, cx| this.set_disc_style(style, cx),
                    &panel,
                ));
            }
            submenu
        });
        let menu = menu.item(PopupMenuItem::submenu(
            rox_i18n::t!("cover-disc-style"),
            submenu,
        ));
        let panel = cx.entity();
        let submenu = PopupMenu::build(window, cx, move |submenu, _, cx| {
            panel::follow_panel(&panel, cx);
            let mut submenu = submenu.check_side(gpui_component::Side::Right);
            for (label, fit) in Self::fit_picks() {
                submenu = submenu.item(panel::check_row(
                    label,
                    None,
                    move |this: &Self| this.config.fit == fit,
                    move |this, cx| this.set_fit(fit, cx),
                    &panel,
                ));
            }
            submenu
        });
        let menu = menu.item(PopupMenuItem::submenu(rox_i18n::t!("cover-fit"), submenu));
        let panel = cx.entity();
        menu.separator().item(panel::check_row(
            rox_i18n::t!("cover-spin-disc"),
            Some(icons::REFRESH_CW),
            |this: &Self| this.config.spin,
            |this, cx| this.set_spin(!this.config.spin, cx),
            &panel,
        ))
    }
}

impl PanelSettings for CoverArtPanel {
    fn state(&self) -> AppState {
        self.state.clone()
    }

    fn chrome(&self) -> &PanelChrome {
        &self.config.chrome
    }

    fn chrome_mut(&mut self) -> &mut PanelChrome {
        &mut self.config.chrome
    }

    fn set_custom_title(&mut self, title: Option<String>, cx: &mut Context<Self>) {
        self.config.chrome.title = title;
        panel::refresh_tab_panel(&self.tab_panel, cx);
        cx.notify();
    }

    fn pages(&self) -> &'static [(&'static str, &'static str)] {
        &[("Content", icons::IMAGE)]
    }

    fn page_body(
        &mut self,
        _page: &'static str,
        q: &Query,
        _window: &mut Window,
        cx: &mut Context<Self>,
    ) -> PageBody {
        let spin = self.config.spin;
        PageBody::new().section(Section::bare(q, |rows| {
            let rows = source::source_rows(
                rows,
                self.config.source,
                |this: &mut Self, source, cx| {
                    this.config.source = source;
                    cx.notify();
                },
                cx,
            );

            let rows = rows.keyed(
                "cover-artwork",
                &["front", "disc", "back", "artist", "art"],
                panel::choices_shared(
                    &Self::art_picks(),
                    self.config.art,
                    |this: &mut Self, art, cx| this.set_art(art, cx),
                    cx,
                ),
            );

            let rows = align_rows(
                rows,
                self.config.align,
                |this: &mut Self, align, cx| {
                    this.config.align = align;
                    cx.notify();
                },
                cx,
            );

            let rows = rows.keyed(
                "cover-fit",
                &[
                    "fit",
                    "fill",
                    "crop",
                    "stretch",
                    "letterbox",
                    "aspect",
                    "ratio",
                ],
                panel::choices_shared(
                    &Self::fit_picks(),
                    self.config.fit,
                    |this: &mut Self, fit, cx| this.set_fit(fit, cx),
                    cx,
                ),
            );

            let styles: Vec<_> = DISC_STYLES
                .iter()
                .map(|(key, style)| (rox_i18n::t!(*key), *style))
                .collect();
            let rows = rows.keyed(
                "cover-disc-style",
                &["cd", "vinyl", "label"],
                panel::choices_shared(
                    &styles,
                    self.config.disc_style,
                    |this: &mut Self, style, cx| this.set_disc_style(style, cx),
                    cx,
                ),
            );

            let rows = rows.keyed(
                "cover-spin",
                &["rotate", "turntable"],
                panel::toggle(
                    self.config.spin,
                    |this: &mut Self, on, cx| this.set_spin(on, cx),
                    cx,
                ),
            );

            rows.when(spin, |rows| {
                let rpm = spin_rpm_fraction(self.config.spin_rpm).clamp(0., 1.);
                let ramp = (self.config.spin_ramp / SPIN_RAMP_MAX).clamp(0., 1.);
                rows.keyed(
                    "cover-spin-speed",
                    &["rpm", "speed"],
                    panel::value_slider_edit_over(
                        &self.rpm_scrub,
                        &self.value_edit,
                        rpm,
                        format!(
                            "{} rpm",
                            rox_i18n::format::format_int(self.config.spin_rpm.round() as i64)
                        ),
                        format!("{}", self.config.spin_rpm.round() as u32),
                        spin_rpm_fraction(SPIN_RPM_TYPED_MAX),
                        spin_rpm_fraction,
                        |this: &mut Self, fraction, cx| {
                            this.config.spin_rpm =
                                (SPIN_RPM_MIN + fraction * (SPIN_RPM_MAX - SPIN_RPM_MIN)).round();
                            cx.notify();
                        },
                        cx,
                    ),
                )
                .keyed(
                    "cover-spin-ramp",
                    &["ramp", "acceleration"],
                    panel::value_slider_edit(
                        &self.ramp_scrub,
                        &self.value_edit,
                        ramp,
                        format!(
                            "{}s",
                            rox_i18n::format::format_float(f64::from(self.config.spin_ramp), 1)
                        ),
                        format!("{:.1}", self.config.spin_ramp),
                        |v| v / SPIN_RAMP_MAX,
                        |this: &mut Self, fraction, cx| {
                            this.config.spin_ramp =
                                (fraction * SPIN_RAMP_MAX * 10.0).round() / 10.0;
                            cx.notify();
                        },
                        cx,
                    ),
                )
            })
        }))
    }
}

impl EventEmitter<PanelEvent> for CoverArtPanel {}

impl Focusable for CoverArtPanel {
    fn focus_handle(&self, _cx: &App) -> FocusHandle {
        self.focus.clone()
    }
}

impl Panel for CoverArtPanel {
    fn panel_name(&self) -> &'static str {
        "cover art"
    }

    rox_panel_api::opens_settings!();

    fn title(&mut self, _window: &mut Window, _cx: &mut Context<Self>) -> impl IntoElement {
        panel::title_text(
            self.config.chrome.title.as_deref(),
            rox_i18n::t!("cover-title"),
        )
    }

    rox_panel_api::chrome_panel!();

    fn inner_padding(&self, _cx: &App) -> bool {
        false
    }

    fn min_size(&self, _cx: &App) -> gpui::Size<gpui::Pixels> {
        crate::panel::chrome_min_size(
            &self.config.chrome,
            gpui::size(
                rox_dock::resizable::PANEL_MIN_SIZE,
                rox_dock::resizable::PANEL_MIN_SIZE,
            ),
        )
    }

    fn on_added_to(
        &mut self,
        tab_panel: WeakEntity<TabPanel>,
        _window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.tab_panel = Some(tab_panel.clone());
        self.state
            .tab_hosts
            .update(cx, |hosts, _| hosts.report(tab_panel));
    }

    fn on_removed(&mut self, _window: &mut Window, _cx: &mut Context<Self>) {
        self.tab_panel = None;
    }

    fn dropdown_menu(
        &mut self,
        menu: PopupMenu,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> PopupMenu {
        let menu = self.config_menu(menu, window, cx);
        let menu = panel_settings::rename_item(
            menu,
            &cx.entity(),
            self,
            self.tab_panel.clone(),
            window,
            cx,
        );
        let menu = panel_settings::settings_item(menu, &cx.entity(), cx);
        let menu = panel::duplicate_item(
            menu,
            &cx.entity(),
            self.tab_panel.clone(),
            |this, _window, cx| {
                let (state, config) = {
                    let panel = this.read(cx);
                    (panel.state.clone(), panel.config.clone())
                };
                CoverArtPanel::new(state, config, cx)
            },
        );
        panel::popout_item(
            menu,
            &cx.entity(),
            self.tab_panel.clone(),
            self.state.clone(),
            window,
        )
    }
}

/// Takes the square a cover would, so a track without one leaves no hole in the layout.
fn stand_in(icon: &'static str, rounding: Option<f32>) -> Div {
    let mut sleeve = div()
        .w_full()
        .max_h_full()
        .rounded(rounding.map_or(tokens::RADIUS, px))
        .bg(palette::bg_control())
        .flex()
        .items_center()
        .justify_center();
    sleeve.style().aspect_ratio = Some(1.0);

    sleeve.child(
        svg()
            .path(icon)
            .size(relative(0.3))
            .text_color(palette::text_faint()),
    )
}

/// gpui content masks stay rectangular, so the art applies the theme's rounding itself.
/// `overlay` lands over the art's own box, not the panel's.
fn layer(
    slide: &Slide,
    angle: f32,
    opacity: f32,
    align: Align,
    rounding: Option<f32>,
    fit: CoverFit,
    overlay: Option<AnyElement>,
) -> AnyElement {
    let base = justify(
        div()
            .absolute()
            .inset_0()
            .flex()
            .items_center()
            .opacity(opacity),
        align,
    );

    match slide {
        Slide::Blank => base,
        Slide::Empty => {
            let mut sleeve = div()
                .w_full()
                .max_h_full()
                .rounded(tokens::RADIUS)
                .border_1()
                .border_color(palette::border())
                .flex()
                .items_center()
                .justify_center();
            sleeve.style().aspect_ratio = Some(1.0);
            base.p(tokens::SPACE_SM).child(
                sleeve.child(
                    svg()
                        .path(crate::assets::icons::MUSIC)
                        .size(relative(0.35))
                        .text_color(palette::text_faint()),
                ),
            )
        }

        Slide::Disc => base.child(stand_in(crate::assets::icons::DISC, rounding)),
        Slide::Radio => base.child(stand_in(crate::assets::icons::RADIO, rounding)),
        Slide::Live(image, _) if fit != CoverFit::Letterbox => base
            .child(
                img(image.clone())
                    .object_fit(fit.object_fit())
                    .size_full()
                    .when_some(rounding, |d, radius| d.rounded(px(radius))),
            )
            .children(overlay),
        Slide::Live(image, ratio) => {
            let mut frame = div().w_full().max_h_full().relative();
            frame.style().aspect_ratio = Some(*ratio);
            base.child(
                frame
                    .child(
                        img(image.clone())
                            .object_fit(ObjectFit::Contain)
                            .size_full()
                            .when_some(rounding, |d, radius| d.rounded(px(radius))),
                    )
                    .children(overlay),
            )
        }

        Slide::Art(_, _, Some(disc)) => {
            let disc = disc.clone();
            let mut frame = div().w_full().max_h_full().relative();
            frame.style().aspect_ratio = Some(1.0);
            base.child(
                frame
                    .child(
                        canvas(
                            |_, _, _| (),
                            move |bounds, _, window, _| {
                                let _ = window.paint_image_transformed(
                                    bounds,
                                    Corners::default(),
                                    disc,
                                    0,
                                    false,
                                    Transformation::rotate(radians(angle)),
                                );
                            },
                        )
                        .size_full(),
                    )
                    .children(overlay),
            )
        }

        Slide::Art(image, _, None) if fit != CoverFit::Letterbox => base
            .child(
                img(image.clone())
                    .object_fit(fit.object_fit())
                    .size_full()
                    .when_some(rounding, |d, radius| d.rounded(px(radius))),
            )
            .children(overlay),
        Slide::Art(image, ratio, None) => {
            let mut frame = div().w_full().max_h_full().relative();
            frame.style().aspect_ratio = Some(*ratio);
            base.child(
                frame
                    .child(
                        img(image.clone())
                            .object_fit(ObjectFit::Contain)
                            .size_full()
                            .when_some(rounding, |d, radius| d.rounded(px(radius))),
                    )
                    .children(overlay),
            )
        }
    }
    .into_any_element()
}

impl Render for CoverArtPanel {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let chrome = self.config.chrome.clone();

        let focus = self.focus.clone();
        panel::themed(&chrome, || self.body(window, cx).track_focus(&focus))
    }
}

impl CoverArtPanel {
    fn body(&mut self, window: &mut Window, cx: &mut Context<Self>) -> Div {
        match self.resolved.get(self.config.source, &self.state, cx) {
            None => self.retarget(Slide::Empty, cx),
            Some(key) if self.on_air(&key, cx) => {
                let target = match self.state.now_art.read(cx).live_art() {
                    Some(image) => {
                        let ratio = self.live_ratio(&image);
                        Slide::Live(image, ratio)
                    }

                    None => Slide::Radio,
                };
                self.retarget(target, cx);
            }
            Some(key) => {
                let remote = (!key.is_local()).then(|| key.source.clone());
                let stand_in = if key.origin() == Origin::Radio {
                    Slide::Radio
                } else {
                    Slide::Disc
                };
                let path = key.path;
                self.ensure_art(&path, remote, cx);
                let target = match &self.art {
                    Some((cached, art)) if *cached == path => Some(match art {
                        Some((image, ratio, base)) => {
                            Slide::Art(image.clone(), *ratio, base.clone())
                        }
                        None => stand_in,
                    }),
                    _ => None,
                };
                if let Some(target) = target {
                    self.retarget(target, cx);
                }
            }
        }

        let shape = match &self.to {
            Slide::Blank => 0.0,
            Slide::Empty | Slide::Disc | Slide::Radio | Slide::Art(_, _, Some(_)) => 1.0,
            Slide::Art(_, _, None) | Slide::Live(..) if self.config.fit != CoverFit::Letterbox => {
                -1.0
            }
            Slide::Art(_, ratio, None) | Slide::Live(_, ratio) => *ratio,
        };
        panel::shader::note_content_shape(cx.entity().entity_id(), shape);

        let has_disc = self.to.disc_base().is_some() || self.from.disc_base().is_some();
        let still = rox_core::settings::reduce_motion();
        let mut spinning = false;
        if has_disc {
            let dt = self.spin_tick.elapsed().as_secs_f32().min(0.1);
            let full = self.config.spin_rpm.max(0.0) * TAU / 60.0;
            let target = if self.config.spin && !still && self.state.player.read(cx).is_playing() {
                full
            } else {
                0.0
            };
            if still || self.config.spin_ramp <= f32::EPSILON || full <= f32::EPSILON {
                self.velocity = target;
            } else {
                let step = full / self.config.spin_ramp * dt;
                self.velocity += (target - self.velocity).clamp(-step, step);
            }
            self.angle = (self.angle + self.velocity * dt).rem_euclid(TAU);
            spinning = self.velocity != 0.0 || target != 0.0;
        }
        self.spin_tick = Instant::now();

        let u = rox_core::settings::motion_progress(self.fade_at, tokens::EASE_SECS);
        if u < 1.0 || spinning {
            window.request_animation_frame();
        }

        let u = u * u * (3.0 - 2.0 * u);

        let angle = self.angle;
        let align = self.config.align;
        let rounding = self.config.chrome.theme.rounding;
        let fit = self.config.fit;
        // Absolute insets resolve against the container minus its border only, so the theme's
        // padding on the root would never apply to them.
        let overlay = self.to.inspectable().then(|| self.inspect_button(cx));
        let inner = div().size_full().relative();
        let inner = if u >= 1.0 {
            inner.child(layer(&self.to, angle, 1.0, align, rounding, fit, overlay))
        } else {
            let floor = if matches!(self.to, Slide::Art(_, _, None)) {
                1.0
            } else {
                1.0 - u
            };
            inner
                .child(layer(&self.from, angle, floor, align, rounding, fit, None))
                .child(layer(&self.to, angle, u, align, rounding, fit, overlay))
        };
        div()
            .size_full()
            .bg(palette::bg_root())
            .relative()
            .group(COVER_GROUP)
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(|this, event: &MouseDownEvent, _, cx| {
                    if event.click_count > 1 {
                        this.inspect(cx);
                    }
                }),
            )
            .child(inner)
    }

    /// Covers the art's box: it measures that box for the next frame, and holds the button in its
    /// bottom right corner while the box has room for one.
    fn inspect_button(&self, cx: &mut Context<Self>) -> AnyElement {
        let roomy = self.art_size.get().is_some_and(inspect_fits);

        let art_size = self.art_size.clone();
        let panel = cx.entity().downgrade();
        let measure = canvas(
            move |bounds, _, cx| {
                art_size.set(Some(bounds.size));

                if inspect_fits(bounds.size) != roomy {
                    panel.update(cx, |_, cx| cx.notify()).ok();
                }
            },
            |_, _, _, _| {},
        )
        .absolute()
        .size_full();

        let base = palette::bg_root_opaque();
        let button = roomy.then(|| {
            div()
                .id("cover-inspect")
                .absolute()
                .right(tokens::SPACE_SM)
                .bottom(tokens::SPACE_SM)
                .size(px(INSPECT_BUTTON))
                .rounded_full()
                .bg(palette::alpha(base, 0xCC))
                .border_1()
                .border_color(palette::alpha(palette::text_bright(), 0x33))
                .flex()
                .items_center()
                .justify_center()
                .cursor_pointer()
                .opacity(0.)
                .group_hover(COVER_GROUP, |d| d.opacity(1.))
                .hover(|d| d.bg(palette::alpha(base, 0xF0)))
                .tooltip(|window, cx| Tooltip::new(rox_i18n::t!("cover-inspect")).build(window, cx))
                .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
                .on_click(cx.listener(|this, _: &ClickEvent, _, cx| this.inspect(cx)))
                .child(
                    svg()
                        .path(icons::SEARCH)
                        .size(px(14.))
                        .text_color(palette::text_bright()),
                )
        });

        div()
            .absolute()
            .inset_0()
            .child(measure)
            .children(button)
            .into_any_element()
    }
}

#[cfg(test)]
mod tests {
    use std::collections::HashSet;

    use super::*;

    #[test]
    fn builtin_presets_round_trip_through_the_dump() {
        let presets = builtin_presets();
        let keys: HashSet<_> = presets.iter().map(|(key, _)| *key).collect();
        assert_eq!(keys.len(), presets.len());

        for (key, config) in presets {
            let info = rox_dock::PanelInfo::panel(serde_json::to_value(&config).unwrap());
            let back: CoverConfig = panel::config_from_info(&info);

            assert!(back.source == config.source, "{key}");
            assert!(back.art == config.art, "{key}");
            assert!(back.align == config.align, "{key}");
            assert_eq!(back.fit, config.fit, "{key}");
            assert_eq!(back.spin, config.spin, "{key}");
            assert_eq!(back.spin_rpm, config.spin_rpm, "{key}");
            assert_eq!(back.spin_ramp, config.spin_ramp, "{key}");
            assert!(back.disc_style == config.disc_style, "{key}");
            assert!(back.chrome.title.is_none(), "{key}");
        }
    }

    #[test]
    fn a_saved_stretch_bool_still_loads_as_its_fit() {
        let load = |value: serde_json::Value| -> CoverConfig {
            panel::config_from_info(&rox_dock::PanelInfo::panel(value))
        };

        assert_eq!(
            load(serde_json::json!({ "stretch": true })).fit,
            CoverFit::Stretch
        );
        assert_eq!(
            load(serde_json::json!({ "stretch": false })).fit,
            CoverFit::Letterbox
        );
        assert_eq!(load(serde_json::json!({})).fit, CoverFit::Letterbox);

        let crop = CoverConfig {
            fit: CoverFit::Crop,
            ..CoverConfig::default()
        };
        assert_eq!(
            load(serde_json::to_value(&crop).unwrap()).fit,
            CoverFit::Crop
        );
    }

    #[test]
    fn only_art_with_room_gets_the_inspect_button() {
        let image = Arc::new(Image::from_bytes(ImageFormat::Png, Vec::new()));

        assert!(Slide::Art(image.clone(), 1.0, None).inspectable());
        assert!(Slide::Live(image, 1.0).inspectable());
        for stand_in in [Slide::Blank, Slide::Empty, Slide::Disc, Slide::Radio] {
            assert!(!stand_in.inspectable());
        }

        let side = |w: f32, h: f32| gpui::size(px(w), px(h));
        assert!(inspect_fits(side(INSPECT_MIN_SIDE, INSPECT_MIN_SIDE)));
        assert!(inspect_fits(side(400., 300.)));
        assert!(
            !inspect_fits(side(400., INSPECT_MIN_SIDE - 1.)),
            "a wide strip is as short as its height"
        );
        assert!(!inspect_fits(side(40., 40.)));
    }

    #[test]
    fn a_typed_spin_speed_past_the_slider_survives_a_reload() {
        let fast = CoverConfig {
            spin_rpm: 600.0,
            ..CoverConfig::default()
        };
        let info = rox_dock::PanelInfo::panel(serde_json::to_value(&fast).unwrap());
        let back: CoverConfig = panel::config_from_info(&info);
        assert_eq!(back.spin_rpm, 600.0);

        let fraction = spin_rpm_fraction(600.0);
        assert!(fraction > 1.0 && fraction <= spin_rpm_fraction(SPIN_RPM_TYPED_MAX));
        assert_eq!(
            (SPIN_RPM_MIN + fraction * (SPIN_RPM_MAX - SPIN_RPM_MIN)).round(),
            600.0
        );
    }
}
