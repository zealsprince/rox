use std::cell::Cell;
use std::f32::consts::{PI, TAU};
use std::path::{Path, PathBuf};
use std::rc::Rc;
use std::sync::Arc;
use std::time::Instant;

use gpui::{
    AnyElement, App, ClickEvent, Context, Corners, CursorStyle, Div, EventEmitter, FocusHandle,
    Focusable, HitboxBehavior, Image, ImageFormat, ImageSource, MouseButton, MouseDownEvent,
    MouseMoveEvent, MouseUpEvent, ObjectFit, Pixels, Point, RenderImage, SharedString, Size,
    Stateful, Subscription, Task, Transformation, WeakEntity, Window, canvas, div, img, prelude::*,
    px, radians, relative, svg,
};
use gpui_component::menu::{PopupMenu, PopupMenuItem};
use gpui_component::tooltip::Tooltip;
use image::Frame;
use rox_dock::{Panel, PanelEvent, TabPanel};
use rox_library::art::AnimatedCover;
use rox_library::cue::{Origin, SourceId, TrackKey};
use rox_net::providers;
use rox_services::album_cover::{self, Album, Picture};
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
use crate::reel::{self, Face, Found as Moving, Reel, Screen};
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

/// How long a disc let go of takes to get most of the way back to its own speed.
const COAST_SECS: f32 = 0.9;
/// What a coasting disc sheds on top of that, in radians a second each second. Easing alone
/// leaves it creeping for seconds after the eye has called it stopped.
const COAST_DRAG: f32 = 0.8;
/// Within this of its own speed, in radians a second, a coasting disc is back on it.
const COAST_DONE: f32 = 0.02;
/// The fastest a throw turns the disc, in radians a second: about 290 rpm, well short of where
/// a frame's turn starts to read as backwards.
const THROW_MAX: f32 = 30.0;
/// A pointer that sat this long before letting go was holding the disc still, not throwing it.
/// The action Escape sends an open menu.
const MENU_CANCEL: &str = "ui::Cancel";
const THROW_STALE_SECS: f32 = 0.08;
/// What a disc that isn't set to spin turns at for the sound under a hand, in rpm.
const RECORD_RPM: f32 = 100. / 3.;

const COVER_GROUP: &str = "cover-art";

const INSPECT_BUTTON: f32 = 26.;

/// Below this on its shorter side the art keeps its corner: the button would cover a good part
/// of it, and a double-click still opens the inspector.
const INSPECT_MIN_SIDE: f32 = 96.;

/// Below this the confirm button drops its label, which would run under the search button.
const CONFIRM_LABEL_MIN: f32 = 200.;

/// How strongly a suggested cover shows before it's confirmed.
const SUGGESTED_OPACITY: f32 = 0.4;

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

    #[serde(default = "default_animated")]
    pub animated: bool,
}

fn default_animated() -> bool {
    true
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
            animated: true,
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
    /// Found online for an album without a cover, and in none of its files.
    Suggested(Arc<Image>, f32),
    Art(Arc<Image>, f32, Option<Arc<RenderImage>>),
    /// The album's moving cover. Whatever else asks for the cover gets the still beside it.
    Moving(Rc<Face>),
}

impl Slide {
    fn same(&self, other: &Slide) -> bool {
        match (self, other) {
            (Slide::Blank, Slide::Blank)
            | (Slide::Empty, Slide::Empty)
            | (Slide::Disc, Slide::Disc)
            | (Slide::Radio, Slide::Radio) => true,
            (Slide::Live(a, _), Slide::Live(b, _))
            | (Slide::Suggested(a, _), Slide::Suggested(b, _)) => a.id() == b.id(),
            (Slide::Art(a, _, base_a), Slide::Art(b, _, base_b)) => {
                a.id() == b.id()
                    && match (base_a, base_b) {
                        (Some(a), Some(b)) => Arc::ptr_eq(a, b),
                        (None, None) => true,
                        _ => false,
                    }
            }
            (Slide::Moving(a), Slide::Moving(b)) => Rc::ptr_eq(a, b),
            _ => false,
        }
    }

    fn inspectable(&self) -> bool {
        matches!(self, Slide::Art(..) | Slide::Live(..) | Slide::Moving(_))
    }

    /// The image this panel decoded for itself, and so has to drop.
    fn owned(&self) -> Option<&Arc<Image>> {
        match self {
            Slide::Art(image, ..) | Slide::Suggested(image, _) => Some(image),
            _ => None,
        }
    }

    fn disc_base(&self) -> Option<&Arc<RenderImage>> {
        match self {
            Slide::Art(_, _, Some(base)) => Some(base),
            _ => None,
        }
    }
}

type LoadedArt = Option<(Arc<Image>, f32, Option<Arc<RenderImage>>)>;

/// Why a track without a cover gets no search. A pick is saved into the album's files, so there
/// has to be one that takes it.
#[derive(Clone, Debug, PartialEq)]
enum Blocked {
    Remote,
    /// A local file the library doesn't list.
    Unlisted,
    Missing,
    /// The file's extension, as the tooltip shows it.
    Format(String),
    Offline,
}

impl Blocked {
    fn reason(&self) -> SharedString {
        match self {
            Blocked::Remote => rox_i18n::t!("cover-search-blocked-remote"),
            Blocked::Unlisted => rox_i18n::t!("cover-search-blocked-unlisted"),
            Blocked::Missing => rox_i18n::t!("cover-search-blocked-missing"),
            Blocked::Format(format) => {
                rox_i18n::t!("cover-search-blocked-format", format = format.clone())
            }
            Blocked::Offline => rox_i18n::t!(
                "cover-search-blocked-offline",
                page = rox_i18n::t!("settings-page-providers").to_string()
            ),
        }
    }
}

/// Whether a cover could be saved for the album. Reads the files.
fn takes_cover(album: &Album) -> Result<(), Blocked> {
    if album.takes_cover() {
        return Ok(());
    }

    let there = album.tracks.iter().find(|track| track.path.exists());
    let Some(track) = there else {
        return Err(Blocked::Missing);
    };
    let format = track.path.extension().unwrap_or_default();
    Err(Blocked::Format(format.to_string_lossy().to_uppercase()))
}

/// What the panel can do about an album without a cover.
struct Offer {
    album: Album,
    /// Whether this one searches by itself.
    auto: bool,
    /// Whether any of the album's files takes a cover. None until they've been read.
    takes: Option<Result<(), Blocked>>,
    found: Option<Found>,
    writing: bool,
    /// Dropped with the offer, so an album that leaves the panel is no longer searched for.
    _search: Option<Task<()>>,
}

#[derive(Clone)]
struct Found {
    picture: Arc<Picture>,
    image: Arc<Image>,
    ratio: f32,
}

impl Offer {
    fn new(album: Album, auto: bool) -> Self {
        Offer {
            album,
            auto,
            takes: None,
            found: None,
            writing: false,
            _search: None,
        }
    }

    /// Whether this offer still stands for `album`: another track of it changes nothing.
    fn stands(&self, album: &Album, auto: bool) -> bool {
        self.auto == auto && self.album == *album
    }

    /// What a confirm would write, once. None with nothing found or a write already running.
    fn confirm(&mut self) -> Option<(Album, Arc<Picture>)> {
        if self.writing {
            return None;
        }

        let picture = self.found.as_ref()?.picture.clone();
        self.writing = true;
        Some((self.album.clone(), picture))
    }
}

/// A disc in the pointer's hold.
struct Hold {
    /// The pointer's angle round the disc's centre.
    bearing: f32,
    /// How fast the pointer was last turning the disc, in radians a second, and when.
    speed: f32,
    moved: Instant,
}

/// The pointer's angle round the middle of a box, clockwise on screen from three o'clock.
fn bearing(at: Point<Pixels>, art: Size<Pixels>) -> f32 {
    let dx = f32::from(at.x) - f32::from(art.width) / 2.;
    let dy = f32::from(at.y) - f32::from(art.height) / 2.;
    dy.atan2(dx)
}

/// The turn from one bearing to another, the short way round.
fn turn(from: f32, to: f32) -> f32 {
    (to - from + PI).rem_euclid(TAU) - PI
}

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
    /// What the folder of the track in `art` has to play.
    moving: Moving,
    reel: Option<Reel>,
    live_ratio: Option<(u64, f32)>,
    resolved: ResolvedTrack,
    offer: Option<Offer>,
    /// The track `offer` was last checked against. None asks for another check.
    offered: Option<TrackKey>,
    /// Whether the track showing no cover comes from a server or a plugin.
    remote: bool,
    generation: u64,
    from: Slide,
    to: Slide,
    fade_at: Instant,
    angle: f32,
    velocity: f32,
    spin_tick: Instant,
    hold: Option<Hold>,
    /// Let go of and still on its way back to its own speed.
    coasting: bool,
    /// How far the disc has turned, in radians, since a hand took the sound with it. None
    /// when the sound isn't following the disc.
    scratch: Option<f32>,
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
                this.offered = None;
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
                if let Some(image) = slide.owned() {
                    image.clone().remove_asset(cx);
                }

                match slide {
                    Slide::Art(_, _, Some(disc)) => cx.drop_image(disc, None),
                    Slide::Moving(face) => face.clear(cx),
                    _ => {}
                }
            }
            if let Some(reel) = this.reel.take() {
                reel.face().clear(cx);
            }
        });
        CoverArtPanel {
            state,
            config,
            art: None,
            pending: None,
            moving: Moving::default(),
            reel: None,
            live_ratio: None,
            resolved: ResolvedTrack::default(),
            offer: None,
            offered: None,
            remote: false,
            generation: 0,
            from: Slide::Blank,
            to: Slide::Blank,
            fade_at: Instant::now() - std::time::Duration::from_secs_f32(tokens::EASE_SECS),
            angle: 0.0,
            velocity: 0.0,
            spin_tick: Instant::now(),
            hold: None,
            coasting: false,
            scratch: None,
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
        let may_move = !remote && self.can_move();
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
                        let moving = match may_move {
                            true => Moving::beside(&path),
                            false => Moving::Nothing,
                        };
                        (
                            art.and_then(|(bytes, mime)| decode_art(bytes, &mime, disc)),
                            moving,
                        )
                    }
                })
                .await;
            let (loaded, moving) = loaded;
            let landed = this
                .update(cx, |this, cx| {
                    if this.generation != generation {
                        return false;
                    }
                    this.pending = None;
                    this.art = Some((path.clone(), loaded));
                    this.moving = moving;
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

    fn still(&self) -> Option<&Arc<Image>> {
        let (_, art) = self.art.as_ref()?;
        art.as_ref().map(|(image, ..)| image)
    }

    /// Whether the panel is set to a picture that could move. A disc turns the still, and only
    /// the front cover has a moving one.
    fn can_move(&self) -> bool {
        self.config.art == ArtPick::Front && self.disc_mode().is_none()
    }

    /// Whether the cover on show has a moving one, whatever the switch says.
    fn shows_mover(&self) -> bool {
        let of_a_file = matches!(
            self.to,
            Slide::Art(..) | Slide::Moving(_) | Slide::Disc | Slide::Suggested(..)
        );
        of_a_file && self.moving != Moving::Nothing
    }

    fn set_animated(&mut self, on: bool, cx: &mut Context<Self>) {
        self.config.animated = on;
        cx.notify();
    }

    /// Whether the music playing comes from this track's folder. A track that's only selected
    /// shows its still.
    fn album_playing(&self, track: &Path, cx: &App) -> bool {
        let player = self.state.player.read(cx);

        player.is_playing()
            && player
                .now_playing()
                .is_some_and(|now| now.key.is_local() && now.key.path.parent() == track.parent())
    }

    /// The side in pixels a moving cover is worth decoding at, from the art's box as last laid
    /// out.
    fn moving_side(&self, window: &Window) -> u32 {
        let Some(art) = self.art_size.get() else {
            return reel::SIDE_UNKNOWN;
        };
        let (width, height) = (f32::from(art.width), f32::from(art.height));

        let longest = match (&self.reel, self.config.fit) {
            // Cropped, the picture runs past the box on one side.
            (Some(reel), CoverFit::Crop) if reel.face().ratio() > 0. => {
                let ratio = reel.face().ratio();
                let wide = width.max(height * ratio);
                wide.max(wide / ratio)
            }
            _ => width.max(height),
        };

        let density = rox_core::settings::visuals::density(window.scale_factor());
        reel::side_for(longest * density)
    }

    /// Keeps the reel in step with the track on show, and answers the slide it has to show, once
    /// it has one. Call it from render only: each call lets the next frame come.
    fn turn_reel(
        &mut self,
        track: &Path,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Option<Slide> {
        if matches!(self.moving, Moving::NeedsFfmpeg(_)) && rox_services::ffmpeg::available() {
            self.moving = Moving::Nothing;
            self.reload_art(cx);
        }

        let landed = self.art.as_ref().is_some_and(|(shown, _)| shown == track);
        let still = !self.config.animated || rox_core::settings::reduce_motion();
        let cover = match still {
            true => None,
            false => self.moving.plays().cloned(),
        };
        // The next track's folder hasn't been read yet, and it may well be the same album.
        if landed
            && self
                .reel
                .as_ref()
                .is_some_and(|reel| Some(reel.cover()) != cover.as_ref())
        {
            self.stop_reel(cx);
        }

        let playing = self.album_playing(track, cx);
        let side = self.moving_side(window);
        // A still is laid out before there's a box to size the clip for.
        let measured = self.art_size.get().is_some() || self.still().is_none();
        match (&self.reel, cover) {
            (Some(reel), _) => reel.drew(playing, side),
            (None, Some(cover)) if landed && playing && measured => {
                self.reel = Some(Reel::new(cover, side, cx.entity_id(), cx));
            }
            (None, _) => {}
        }

        let face = self.reel.as_ref()?.face();
        face.shown()?;
        let slide = Slide::Moving(face.clone());
        // A still that's fading in finishes first, or the picture under it would jump.
        let faded = rox_core::settings::motion_progress(self.fade_at, tokens::EASE_SECS) >= 1.0;
        (faded || self.to.same(&slide)).then_some(slide)
    }

    /// The last frame stays while its slide is on show.
    fn stop_reel(&mut self, cx: &mut App) {
        let Some(reel) = self.reel.take() else {
            return;
        };

        let slide = Slide::Moving(reel.face().clone());
        if !self.from.same(&slide) && !self.to.same(&slide) {
            reel.face().clear(cx);
        }
    }

    /// A stand-in slide holds no image, so it opens nothing.
    fn inspect(&mut self, cx: &mut Context<Self>) {
        let shown = match &self.to {
            Slide::Art(image, ..) | Slide::Live(image, _) => inspector::Shown::Still(image.clone()),
            Slide::Moving(_) => match &self.reel {
                Some(reel) => inspector::Shown::Clip(reel.cover().clone()),
                None => return,
            },
            Slide::Blank | Slide::Empty | Slide::Disc | Slide::Radio | Slide::Suggested(..) => {
                return;
            }
        };

        let track = match (&self.to, &self.art) {
            (Slide::Art(..) | Slide::Moving(_), Some((path, _))) => self
                .resolved
                .get(self.config.source, &self.state, cx)
                .filter(|key| key.is_local() && key.path == *path)
                .map(|key| key.path),
            _ => None,
        };
        let player = self.state.player.entity_id();
        cx.defer(move |cx| inspector::open(player, shown, track, cx));
    }

    /// Keeps the offer in step with a local track that turned out to have no cover.
    fn check_offer(&mut self, key: &TrackKey, cx: &mut Context<Self>) {
        // A sent copy makes no requests of its own.
        if rox_panel_api::share::mirrored(cx.entity_id()) {
            return;
        }

        let auto = providers::suggest_covers() && providers::art_online();
        let checked = self.offered.as_ref() == Some(key);
        if checked && self.offer.as_ref().is_none_or(|offer| offer.auto == auto) {
            return;
        }

        self.offered = Some(key.clone());
        let Some(album) = Album::of(self.state.library.read(cx), key) else {
            self.offer = None;
            return;
        };
        if self
            .offer
            .as_ref()
            .is_some_and(|offer| offer.stands(&album, auto))
        {
            return;
        }

        let mut offer = Offer::new(album.clone(), auto);
        offer._search = Some(cx.spawn(async move |this, cx| {
            let takes = cx
                .background_executor()
                .spawn({
                    let album = album.clone();
                    async move { takes_cover(&album) }
                })
                .await;
            let refused = takes.is_err();
            this.update(cx, |this, cx| {
                if let Some(offer) = &mut this.offer {
                    offer.takes = Some(takes);
                    cx.notify();
                }
            })
            .ok();
            if refused || !auto {
                return;
            }

            let Some(picture) = album_cover::suggest(album, cx).await else {
                return;
            };
            let found = cx
                .background_executor()
                .spawn(async move {
                    let (image, ratio, _) = decode_art(picture.bytes.clone(), &picture.mime, None)?;
                    Some(Found {
                        picture,
                        image,
                        ratio,
                    })
                })
                .await;
            this.update(cx, |this, cx| {
                if let Some(offer) = &mut this.offer {
                    offer.found = found;
                    cx.notify();
                }
            })
            .ok();
        }));
        self.offer = Some(offer);
    }

    fn drop_offer(&mut self) {
        self.offer = None;
        self.offered = None;
    }

    fn can_search(&self) -> bool {
        matches!(self.to, Slide::Disc | Slide::Suggested(..))
            && self
                .offer
                .as_ref()
                .is_some_and(|offer| offer.takes == Some(Ok(())))
            && providers::art_online()
    }

    /// What stops a search on a track showing no cover. None while its files are being read.
    fn search_blocked(&self) -> Option<Blocked> {
        if !matches!(self.to, Slide::Disc) {
            return None;
        }
        if self.remote {
            return Some(Blocked::Remote);
        }

        self.offered.as_ref()?;
        match &self.offer {
            None => Some(Blocked::Unlisted),
            Some(offer) => match offer.takes.as_ref()? {
                Err(blocked) => Some(blocked.clone()),
                Ok(()) => (!providers::art_online()).then_some(Blocked::Offline),
            },
        }
    }

    fn search_online(&mut self, cx: &mut Context<Self>) {
        if !self.can_search() {
            return;
        }
        let Some(key) = self.offered.clone() else {
            return;
        };

        let (library, now_art) = (self.state.library.clone(), self.state.now_art.clone());
        cx.defer(move |cx| rox_panel_api::openers::cover_matcher(library, now_art, key, cx));
    }

    /// Writes the suggested cover into the album's files.
    fn confirm_cover(&mut self, cx: &mut Context<Self>) {
        let Some((album, picture)) = self.offer.as_mut().and_then(Offer::confirm) else {
            return;
        };
        cx.notify();

        // Detached: a write that has begun finishes whatever the panel goes on to show.
        let library = self.state.library.clone();
        cx.spawn(async move |this, cx| {
            let given = album_cover::give(&library, album.clone(), picture, cx).await;
            if let Err(reason) = &given {
                log::warn!("cover suggestion: save failed: {reason}");
                let line = rox_i18n::t!("cover-suggest-failed", reason = reason.to_string());
                library
                    .update(cx, |library, cx| library.show_status(line, cx))
                    .ok();
            }

            this.update(cx, |this, cx| {
                if let Some(offer) = &mut this.offer
                    && offer.album == album
                {
                    offer.writing = false;
                }
                // Some of the files can have taken it when others failed.
                this.reload_art(cx);
            })
            .ok();
        })
        .detach();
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
        if let Slide::Moving(face) = &slide {
            let playing = self
                .reel
                .as_ref()
                .is_some_and(|reel| Rc::ptr_eq(reel.face(), face));
            if !playing && !self.from.same(&slide) && !self.to.same(&slide) {
                face.clear(cx);
            }
            return;
        }

        let Some(image) = slide.owned().cloned() else {
            return;
        };

        if let Slide::Art(_, _, Some(disc)) = slide {
            let showing =
                |s: &Slide| matches!(s, Slide::Art(_, _, Some(d)) if Arc::ptr_eq(d, &disc));
            if !showing(&self.from) && !showing(&self.to) {
                reel::drop_after_draw(disc, cx);
            }
        }
        let id = image.id();
        // An image's id is its bytes', so a confirmed cover shares its suggestion's.
        let showing = |s: &Slide| s.owned().is_some_and(|img| img.id() == id);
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

    fn can_spin(&self) -> bool {
        self.config.disc_style != DiscStyle::Off || self.config.art == ArtPick::Disc
    }

    fn set_disc_style(&mut self, style: DiscStyle, cx: &mut Context<Self>) {
        self.edit_disc_config(|config| config.disc_style = style, cx);
    }

    fn set_spin(&mut self, on: bool, cx: &mut Context<Self>) {
        self.edit_disc_config(|config| config.spin = on, cx);
        if !on {
            self.angle = 0.0;
            self.velocity = 0.0;
            self.coasting = false;
        }
    }

    /// Whether the disc on show is the record that's playing, so a hand on it is a hand on
    /// the sound.
    fn shows_playing(&mut self, cx: &mut Context<Self>) -> bool {
        let shown = self.resolved.get(self.config.source, &self.state, cx);
        let playing = self.state.player.read(cx).now_playing().map(|now| now.key);

        shown.is_some() && shown == playing
    }

    /// The disc's speed that plays the sound at its own, in radians a second.
    fn record_speed(&self) -> f32 {
        let rpm = match self.config.spin_rpm > f32::EPSILON {
            true => self.config.spin_rpm,
            false => RECORD_RPM,
        };
        rpm * TAU / 60.0
    }

    /// Tells the player where the disc has turned to and how fast it's going.
    fn say_turn(&self, speed: f32, cx: &App) {
        let Some(turned) = self.scratch else {
            return;
        };
        let own = self.record_speed();

        self.state
            .player
            .read(cx)
            .scratch_turn(f64::from(turned / own), f64::from(speed / own));
    }

    /// Gives the sound back to the player.
    fn end_scratch(&mut self, cx: &App) {
        if self.scratch.take().is_some() {
            self.state.player.read(cx).scratch_let_go();
        }
    }

    /// Takes the disc in hand: it stops where it is and turns with the pointer from here.
    fn hold_disc(&mut self, at: Point<Pixels>, art: Size<Pixels>, cx: &mut Context<Self>) {
        // Taken again mid-coast, the sound is still in hand and carries on from where it is.
        let taken = self.shows_playing(cx) && self.state.player.read(cx).scratch_take();
        self.scratch = taken.then_some(0.0);

        self.velocity = 0.0;
        self.coasting = false;
        self.hold = Some(Hold {
            bearing: bearing(at, art),
            speed: 0.0,
            moved: Instant::now(),
        });
        cx.notify();
    }

    fn turn_disc(&mut self, at: Point<Pixels>, art: Size<Pixels>, cx: &mut Context<Self>) {
        let Some(hold) = &mut self.hold else {
            return;
        };

        let to = bearing(at, art);
        let turned = turn(hold.bearing, to);
        let dt = hold.moved.elapsed().as_secs_f32().max(0.001);

        // Smoothed, so one jittery sample at the end doesn't decide the throw.
        hold.speed = hold.speed * 0.5 + (turned / dt) * 0.5;
        hold.bearing = to;
        hold.moved = Instant::now();

        self.angle = (self.angle + turned).rem_euclid(TAU);
        let speed = hold.speed;

        if let Some(total) = &mut self.scratch {
            *total += turned;
        }
        self.say_turn(speed, cx);
        cx.notify();
    }

    /// Lets the disc go with the speed the pointer gave it, to coast back to its own.
    fn release_disc(&mut self, cx: &mut Context<Self>) {
        let Some(hold) = self.hold.take() else {
            return;
        };

        let thrown = hold.moved.elapsed().as_secs_f32() < THROW_STALE_SECS;
        self.velocity = match thrown && !rox_core::settings::reduce_motion() {
            true => hold.speed.clamp(-THROW_MAX, THROW_MAX),
            false => 0.0,
        };
        self.coasting = true;
        self.spin_tick = Instant::now();
        cx.notify();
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

    /// A check row for a pick that can make the cover a disc or stop it being one. A submenu
    /// stays open on a click, and the menu it hangs off was built with or without Spin Disc,
    /// so a pick that changes that closes the menu.
    fn disc_pick_row(
        label: impl Into<SharedString>,
        is_on: impl Fn(&Self) -> bool + 'static,
        pick: impl Fn(&mut Self, &mut Context<Self>) + 'static,
        panel: &gpui::Entity<Self>,
    ) -> PopupMenuItem {
        let weak = panel.downgrade();

        panel::check_row(label, None, is_on, |_, _| {}, panel).on_click(move |_, window, cx| {
            let Some(panel) = weak.upgrade() else { return };

            let stale = panel.update(cx, |this, cx| {
                let could = this.can_spin();
                pick(this, cx);
                cx.notify();
                this.can_spin() != could
            });
            if stale && let Ok(cancel) = cx.build_action(MENU_CANCEL, None) {
                window.dispatch_action(cancel, cx);
            }
        })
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
                submenu = submenu.item(Self::disc_pick_row(
                    label,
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
                submenu = submenu.item(Self::disc_pick_row(
                    rox_i18n::t!(label),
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

        let menu = menu.when(self.shows_mover(), |menu| {
            menu.item(panel::check_row(
                rox_i18n::t!("cover-animated"),
                None,
                |this: &Self| this.config.animated,
                |this, cx| this.set_animated(!this.config.animated, cx),
                &cx.entity(),
            ))
        });

        // Spin turns a disc, so it's offered only where the cover is one: a disc style, or the
        // disc artwork it crops to a disc.
        if !self.can_spin() {
            return menu;
        }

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

impl Screen for CoverArtPanel {
    fn reel_failed(&mut self, cover: &AnimatedCover, cx: &mut Context<Self>) {
        if self.moving.plays() == Some(cover) {
            self.moving = Moving::Nothing;
        }
        cx.notify();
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
        // Spin and its rows are a disc's, as in the context menu.
        let can_spin = self.can_spin();
        let spin = can_spin && self.config.spin;
        let can_move = self.can_move();
        let needs_ffmpeg = (self.config.animated && matches!(self.moving, Moving::NeedsFfmpeg(_)))
            .then(reel::ffmpeg_note);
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

            let rows = rows.when(can_move, |rows| {
                rows.keyed_noted(
                    "cover-animated",
                    reel::SWITCH_KEYWORDS,
                    panel::toggle(
                        self.config.animated,
                        |this: &mut Self, on, cx| this.set_animated(on, cx),
                        cx,
                    ),
                    needs_ffmpeg.into_iter().collect(),
                    |lines| rox_panel_api::pace::note(lines).into_any_element(),
                )
            });

            let rows = rows.when(can_spin, |rows| {
                rows.keyed(
                    "cover-spin",
                    &["rotate", "turntable"],
                    panel::toggle(
                        self.config.spin,
                        |this: &mut Self, on, cx| this.set_spin(on, cx),
                        cx,
                    ),
                )
            });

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
        let shown = self.resolved.get(self.config.source, &self.state, cx);
        let menu = match shown {
            Some(key) => panel::cover_items(menu, &self.state, &key, window, cx),
            None => menu,
        };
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

fn picture(
    base: Div,
    image: ImageSource,
    ratio: f32,
    strength: f32,
    rounding: Option<f32>,
    fit: CoverFit,
    overlay: Option<AnyElement>,
) -> Div {
    let art = img(image)
        .object_fit(fit.object_fit())
        .size_full()
        .opacity(strength)
        .when_some(rounding, |d, radius| d.rounded(px(radius)));
    if fit != CoverFit::Letterbox {
        return base.child(art).children(overlay);
    }

    let mut frame = div().w_full().max_h_full().relative();
    frame.style().aspect_ratio = Some(ratio);
    base.child(frame.child(art).children(overlay))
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

    let strength = match slide {
        Slide::Suggested(..) => SUGGESTED_OPACITY,
        _ => 1.0,
    };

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

        Slide::Disc => base.child(
            stand_in(crate::assets::icons::DISC, rounding)
                .relative()
                .children(overlay),
        ),
        Slide::Radio => base.child(stand_in(crate::assets::icons::RADIO, rounding)),
        Slide::Live(image, ratio) | Slide::Suggested(image, ratio) => picture(
            base,
            image.clone().into(),
            *ratio,
            strength,
            rounding,
            fit,
            overlay,
        ),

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

        Slide::Art(image, ratio, None) => picture(
            base,
            image.clone().into(),
            *ratio,
            strength,
            rounding,
            fit,
            overlay,
        ),

        Slide::Moving(face) => match face.shown() {
            Some(frame) => picture(
                base,
                frame.into(),
                face.ratio(),
                strength,
                rounding,
                fit,
                overlay,
            ),
            None => base,
        },
    }
    .into_any_element()
}

/// A button along the bottom of the art. The caller gives it its side and its width.
fn corner_button(id: &'static str, icon: &'static str) -> Stateful<Div> {
    let base = palette::bg_root_opaque();

    div()
        .id(id)
        .absolute()
        .bottom(tokens::SPACE_SM)
        .h(px(INSPECT_BUTTON))
        .rounded_full()
        .bg(palette::alpha(base, 0xCC))
        .border_1()
        .border_color(palette::alpha(palette::text_bright(), 0x33))
        .flex()
        .items_center()
        .justify_center()
        .cursor_pointer()
        .hover(move |d| d.bg(palette::alpha(base, 0xF0)))
        .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
        .child(
            svg()
                .path(icon)
                .size(px(14.))
                .text_color(palette::text_bright()),
        )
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
            None => {
                self.drop_offer();
                self.stop_reel(cx);
                self.retarget(Slide::Empty, cx);
            }

            Some(key) if self.on_air(&key, cx) => {
                self.drop_offer();
                self.stop_reel(cx);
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
                let path = key.path.clone();
                self.ensure_art(&path, remote, cx);

                let bare = match &self.art {
                    Some((cached, art)) if *cached == path => Some(art.is_none()),
                    _ => None,
                };
                self.remote = bare == Some(true) && !key.is_local();
                match bare {
                    Some(true) if key.is_local() => self.check_offer(&key, cx),

                    Some(_) => self.drop_offer(),

                    None => {}
                }
                let found = self.offer.as_ref().and_then(|offer| offer.found.as_ref());

                let target = match &self.art {
                    Some((cached, art)) if *cached == path => Some(match art {
                        Some((image, ratio, base)) => {
                            Slide::Art(image.clone(), *ratio, base.clone())
                        }
                        None => match found {
                            Some(found) => Slide::Suggested(found.image.clone(), found.ratio),
                            None => stand_in,
                        },
                    }),
                    _ => None,
                };
                let target = self.turn_reel(&path, window, cx).or(target);
                if let Some(target) = target {
                    self.retarget(target, cx);
                }
            }
        }

        let shape = match &self.to {
            Slide::Blank => 0.0,
            Slide::Empty | Slide::Disc | Slide::Radio | Slide::Art(_, _, Some(_)) => 1.0,
            Slide::Art(_, _, None) | Slide::Live(..) | Slide::Suggested(..) | Slide::Moving(_)
                if self.config.fit != CoverFit::Letterbox =>
            {
                -1.0
            }
            Slide::Art(_, ratio, None) | Slide::Live(_, ratio) | Slide::Suggested(_, ratio) => {
                *ratio
            }
            Slide::Moving(face) => face.ratio(),
        };
        panel::shader::note_content_shape(cx.entity().entity_id(), shape);

        let has_disc = self.to.disc_base().is_some() || self.from.disc_base().is_some();
        let still = rox_core::settings::reduce_motion();
        let mut spinning = false;
        if !has_disc {
            self.hold = None;
            self.end_scratch(cx);
        }

        // A hand holding still sends no moves, and the sound has to hear that it stopped.
        if let Some(hold) = &self.hold
            && self.scratch.is_some()
        {
            let moving = hold.moved.elapsed().as_secs_f32() < THROW_STALE_SECS;
            self.say_turn(if moving { hold.speed } else { 0.0 }, cx);
            spinning = true;
        }
        if has_disc && self.hold.is_none() {
            let dt = self.spin_tick.elapsed().as_secs_f32().min(0.1);
            let full = self.config.spin_rpm.max(0.0) * TAU / 60.0;
            let target = if self.config.spin && !still && self.state.player.read(cx).is_playing() {
                full
            } else {
                0.0
            };

            if still {
                self.velocity = target;
                self.coasting = false;
            } else if self.coasting {
                // A throw eases back on its own clock: the ramp is the motor's, and a disc with
                // no ramp or no spin still has to carry what the hand gave it.
                let off = target - self.velocity;
                let eased = off * (1.0 - (-dt / COAST_SECS).exp());
                let drag = COAST_DRAG * dt;
                self.velocity += (eased + drag.copysign(off)).clamp(-off.abs(), off.abs());

                if (self.velocity - target).abs() < COAST_DONE {
                    self.velocity = target;
                    self.coasting = false;
                }
            } else if self.config.spin_ramp <= f32::EPSILON || full <= f32::EPSILON {
                self.velocity = target;
            } else {
                let step = full / self.config.spin_ramp * dt;
                self.velocity += (target - self.velocity).clamp(-step, step);
            }

            self.angle = (self.angle + self.velocity * dt).rem_euclid(TAU);
            spinning = self.velocity != 0.0 || target != 0.0;

            // Let go, the sound follows the disc until the disc is back on its own speed.
            if let Some(total) = &mut self.scratch {
                *total += self.velocity * dt;
                self.say_turn(self.velocity, cx);

                if !self.coasting {
                    self.end_scratch(cx);
                }
            }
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
        let blocked = self.search_blocked();
        let overlay =
            (self.to.inspectable() || self.can_search() || self.suggesting() || blocked.is_some())
                .then(|| self.face_overlay(blocked, cx));
        let inner = div().size_full().relative();
        let inner = if u >= 1.0 {
            inner.child(layer(&self.to, angle, 1.0, align, rounding, fit, overlay))
        } else {
            let floor = if matches!(self.to, Slide::Art(_, _, None) | Slide::Moving(_)) {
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
                    if event.click_count < 2 {
                        return;
                    }

                    match this.to.inspectable() {
                        true => this.inspect(cx),
                        false => this.search_online(cx),
                    }
                }),
            )
            .child(inner)
    }

    fn suggesting(&self) -> bool {
        matches!(self.to, Slide::Suggested(..))
    }

    /// Covers the art's box: it measures that box for the next frame, and holds the buttons in
    /// its bottom corners while the box has room for them.
    fn face_overlay(&self, blocked: Option<Blocked>, cx: &mut Context<Self>) -> AnyElement {
        let room = |art: Size<Pixels>| (inspect_fits(art), art.width >= px(CONFIRM_LABEL_MIN));
        let drawn = self.art_size.get().map_or((false, false), room);
        let (roomy, wide) = drawn;

        let art_size = self.art_size.clone();
        let panel = cx.entity().downgrade();
        let measure = canvas(
            move |bounds, _, cx| {
                art_size.set(Some(bounds.size));

                if room(bounds.size) != drawn {
                    panel.update(cx, |_, cx| cx.notify()).ok();
                }
            },
            |_, _, _, _| {},
        )
        .absolute()
        .size_full();

        let inspect = (roomy && self.to.inspectable()).then(|| {
            corner_button("cover-inspect", icons::SEARCH)
                .right(tokens::SPACE_SM)
                .w(px(INSPECT_BUTTON))
                .opacity(0.)
                .group_hover(COVER_GROUP, |d| d.opacity(1.))
                .tooltip(|window, cx| Tooltip::new(rox_i18n::t!("cover-inspect")).build(window, cx))
                .on_click(cx.listener(|this, _: &ClickEvent, _, cx| this.inspect(cx)))
        });

        let search = (roomy && self.can_search()).then(|| {
            corner_button("cover-search", icons::SEARCH)
                .right(tokens::SPACE_SM)
                .w(px(INSPECT_BUTTON))
                .opacity(0.)
                .group_hover(COVER_GROUP, |d| d.opacity(1.))
                .tooltip(|window, cx| {
                    Tooltip::new(rox_i18n::t!("cover-editor-search-online")).build(window, cx)
                })
                .on_click(cx.listener(|this, _: &ClickEvent, _, cx| this.search_online(cx)))
        });

        let blocked = blocked.filter(|_| roomy).map(|blocked| {
            corner_button("cover-search-blocked", icons::SEARCH)
                .right(tokens::SPACE_SM)
                .w(px(INSPECT_BUTTON))
                .cursor_default()
                .opacity(0.)
                .group_hover(COVER_GROUP, |d| d.opacity(0.5))
                .tooltip(move |window, cx| Tooltip::new(blocked.reason()).build(window, cx))
        });

        let hold = self.to.disc_base().is_some().then(|| self.disc_hold(cx));
        let confirm = (roomy && self.suggesting()).then(|| self.confirm_button(wide, cx));
        div()
            .absolute()
            .inset_0()
            .child(measure)
            .children(hold)
            .children(inspect)
            .children(search)
            .children(blocked)
            .children(confirm)
            .into_any_element()
    }

    /// Always shown, unlike the others: the faded cover needs something to say it isn't saved.
    fn confirm_button(&self, wide: bool, cx: &mut Context<Self>) -> Stateful<Div> {
        let writing = self.offer.as_ref().is_some_and(|offer| offer.writing);
        let label = match writing {
            true => rox_i18n::t!("cover-matcher-setting"),
            false => rox_i18n::t!("cover-suggest-confirm"),
        };

        corner_button("cover-confirm", icons::CHECK)
            .left(tokens::SPACE_SM)
            .map(|d| match wide {
                true => d.gap(tokens::SPACE_XS).px(tokens::SPACE_SM).child(
                    div()
                        .text_xs()
                        .text_color(palette::text_bright())
                        .child(label),
                ),
                false => d.w(px(INSPECT_BUTTON)),
            })
            .when(writing, |d| d.opacity(0.5))
            .tooltip(|window, cx| {
                Tooltip::new(rox_i18n::t!("cover-suggest-confirm-hint")).build(window, cx)
            })
            .on_click(cx.listener(|this, _: &ClickEvent, _, cx| this.confirm_cover(cx)))
    }

    /// Lies over a disc and lets the pointer take it: a press holds it, a drag turns it round
    /// its centre, and letting go throws it. The handlers are the window's, so a drag that
    /// leaves the box keeps turning the disc.
    fn disc_hold(&self, cx: &mut Context<Self>) -> AnyElement {
        let held = self.hold.is_some();
        let panel = cx.entity().downgrade();

        canvas(
            |bounds, window, _| window.insert_hitbox(bounds, HitboxBehavior::Normal),
            move |bounds, hitbox, window, _| {
                let cursor = match held {
                    true => CursorStyle::ClosedHand,
                    false => CursorStyle::OpenHand,
                };
                window.set_cursor_style(cursor, &hitbox);

                let (origin, art) = (bounds.origin, bounds.size);

                window.on_mouse_event({
                    let panel = panel.clone();
                    move |event: &MouseDownEvent, phase, window, cx| {
                        // A second click is the inspector's.
                        let takes = phase.bubble()
                            && event.button == MouseButton::Left
                            && event.click_count == 1
                            && hitbox.is_hovered(window);
                        if !takes {
                            return;
                        }

                        let at = event.position - origin;
                        panel
                            .update(cx, |this, cx| this.hold_disc(at, art, cx))
                            .ok();
                    }
                });

                if !held {
                    return;
                }

                window.on_mouse_event({
                    let panel = panel.clone();
                    move |event: &MouseMoveEvent, phase, _, cx| {
                        if !phase.bubble() {
                            return;
                        }

                        // A release outside the window never reaches the up handler, so a move
                        // without the button held ends the hold.
                        let at = event.position - origin;
                        panel
                            .update(cx, |this, cx| match event.pressed_button {
                                Some(MouseButton::Left) => this.turn_disc(at, art, cx),
                                _ => this.release_disc(cx),
                            })
                            .ok();
                    }
                });

                window.on_mouse_event(move |_: &MouseUpEvent, phase, _, cx| {
                    if phase.bubble() {
                        panel.update(cx, |this, cx| this.release_disc(cx)).ok();
                    }
                });
            },
        )
        .absolute()
        .size_full()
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
            assert_eq!(back.animated, config.animated, "{key}");
            assert!(back.chrome.title.is_none(), "{key}");
        }
    }

    #[test]
    fn a_held_disc_turns_the_short_way_with_the_pointer() {
        let art = Size {
            width: px(200.),
            height: px(200.),
        };
        let at = |x: f32, y: f32| bearing(gpui::point(px(x), px(y)), art);

        // Three o'clock to six o'clock is a quarter turn clockwise, as the screen draws it.
        let quarter = turn(at(200., 100.), at(100., 200.));
        assert!((quarter - TAU / 4.).abs() < 1e-5);

        // Across nine o'clock the bearing wraps, and the turn must not go the long way round.
        let across = turn(at(0., 101.), at(0., 99.));
        assert!(across > 0. && across < 0.1, "{across}");
        assert!((turn(at(0., 99.), at(0., 101.)) + across).abs() < 1e-5);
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
    fn a_panel_saved_without_the_animated_setting_has_it_on() {
        let load = |value: serde_json::Value| -> CoverConfig {
            panel::config_from_info(&rox_dock::PanelInfo::panel(value))
        };
        assert!(load(serde_json::json!({ "fit": "crop" })).animated);

        let off = CoverConfig {
            animated: false,
            ..CoverConfig::default()
        };
        assert!(!load(serde_json::to_value(&off).unwrap()).animated);
    }

    #[test]
    fn a_moving_slide_is_the_same_for_as_long_as_its_reel_is() {
        let face = Rc::new(Face::default());
        let slide = Slide::Moving(face.clone());

        assert!(slide.same(&Slide::Moving(face)));
        assert!(!slide.same(&Slide::Moving(Rc::default())));
        assert!(!slide.same(&Slide::Blank));
        assert!(slide.owned().is_none(), "its frames are the face's to drop");
    }

    #[test]
    fn only_art_with_room_gets_the_inspect_button() {
        let image = Arc::new(Image::from_bytes(ImageFormat::Png, Vec::new()));

        assert!(Slide::Art(image.clone(), 1.0, None).inspectable());
        assert!(Slide::Live(image, 1.0).inspectable());
        let suggested =
            Slide::Suggested(Arc::new(Image::from_bytes(ImageFormat::Png, vec![1])), 1.0);
        for stand_in in [
            Slide::Blank,
            Slide::Empty,
            Slide::Disc,
            Slide::Radio,
            suggested,
        ] {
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

    fn album(title: &str) -> Album {
        Album {
            artist: "Air".to_string(),
            title: title.to_string(),
            tracks: vec![TrackKey::from(PathBuf::from(format!("/m/{title}.flac")))],
        }
    }

    fn found(bytes: &[u8]) -> Found {
        Found {
            picture: Arc::new(Picture {
                bytes: bytes.to_vec(),
                mime: "image/png".to_string(),
            }),
            image: Arc::new(Image::from_bytes(ImageFormat::Png, bytes.to_vec())),
            ratio: 1.0,
        }
    }

    #[test]
    fn a_file_that_takes_no_cover_says_why() {
        let tmp = tempfile::tempdir().unwrap();
        let on = |name: &str| Album {
            tracks: vec![TrackKey::from(tmp.path().join(name))],
            ..album("Moon Safari")
        };

        std::fs::write(tmp.path().join("a.wav"), b"RIFF\0\0\0\0WAVEfmt ").unwrap();
        assert_eq!(
            takes_cover(&on("a.wav")),
            Err(Blocked::Format("WAV".to_string()))
        );
        assert_eq!(takes_cover(&on("gone.flac")), Err(Blocked::Missing));
    }

    #[test]
    fn an_offer_stands_for_its_own_album_and_setting_only() {
        let offer = Offer::new(album("Moon Safari"), true);
        assert!(offer.stands(&album("Moon Safari"), true));
        assert!(!offer.stands(&album("Talkie Walkie"), true));
        assert!(
            !offer.stands(&album("Moon Safari"), false),
            "switching the search off or on starts over"
        );
    }

    #[test]
    fn a_confirm_writes_what_is_shown_and_only_once() {
        let mut offer = Offer::new(album("Moon Safari"), true);
        assert!(offer.confirm().is_none(), "nothing found, nothing to write");

        offer.found = Some(found(b"cover"));
        let (into, picture) = offer.confirm().unwrap();
        assert_eq!(into, album("Moon Safari"));
        assert_eq!(picture.bytes, b"cover");
        assert!(offer.confirm().is_none(), "a second press while it writes");
    }

    #[test]
    fn a_confirmed_cover_still_counts_as_its_suggestions_image() {
        let found = found(b"cover");
        let suggested = Slide::Suggested(found.image.clone(), 1.0);
        let saved = Slide::Art(
            Arc::new(Image::from_bytes(ImageFormat::Png, b"cover".to_vec())),
            1.0,
            None,
        );

        assert!(
            !suggested.same(&saved),
            "the panel moves on to the saved one"
        );
        assert_eq!(
            suggested.owned().map(|image| image.id()),
            saved.owned().map(|image| image.id())
        );
    }

    #[test]
    fn a_saved_auto_search_key_is_ignored() {
        let mut dump = serde_json::to_value(CoverConfig {
            fit: CoverFit::Crop,
            ..CoverConfig::default()
        })
        .unwrap();
        dump["auto_search"] = true.into();

        let back: CoverConfig = panel::config_from_info(&rox_dock::PanelInfo::panel(dump));
        assert_eq!(back.fit, CoverFit::Crop);

        let saved = serde_json::to_value(&back).unwrap();
        assert!(saved.get("auto_search").is_none());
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
