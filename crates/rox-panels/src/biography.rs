use std::collections::{HashMap, HashSet};
use std::sync::Arc;
use std::time::{Duration, Instant};

use gpui::{
    App, Context, Div, Entity, EventEmitter, FocusHandle, Focusable, MouseButton, MouseDownEvent,
    ObjectFit, Pixels, Rgba, ScrollHandle, SharedString, Stateful, Subscription, WeakEntity,
    Window, div, img, linear_color_stop, linear_gradient, point, prelude::*, px, svg,
};
use gpui_component::menu::{ContextMenuExt, PopupMenu, PopupMenuItem};
use gpui_component::scroll::Scrollbar;
use gpui_component::text::{TextView, TextViewStyle};
use gpui_component::tooltip::Tooltip;
use gpui_component::{Icon, Sizable, Size};
use rox_core::fmt::fmt_count;
use rox_dock::{Panel, PanelEvent, TabPanel};
use rox_library::cue::TrackKey;
use rox_library::projection::FilterField;
use rox_net::providers::lastfm::{BioLink, TopTrack};
use rox_net::providers::theaudiodb::ArtistProfile;
use rox_panel_api::spin::Spinner;
use rox_services::plugins;
use serde::{Deserialize, Serialize};

use crate::artists::{self, Artist, SizedImage};
use crate::assets::icons;
use crate::catalog::LibraryEvent;
use crate::design::{palette, tokens};
use crate::panel::{
    self, AppState, PageBody, PanelChrome, PanelSettings, Query, Rows, ScrubState, Section,
};
use crate::panel_settings;
use crate::providers;
use crate::query::shared_query::{self, SharedQuery};
use crate::selection::SelectionEvent;
use crate::settings::ui as settings_ui;
use crate::source::{self, ResolvedTrack, TrackSource};
use crate::unknown_play::{self, Lookup, Picker};

const HEADER_H_DEFAULT: f32 = 200.;
const HEADER_H_MIN: f32 = 40.;
const HEADER_H_MAX: f32 = 4000.;

const HEADER_ARROW: f32 = 28.;

const OVERLAY_SCRIM_H: f32 = 56.;

const BIO_H_DEFAULT: f32 = 240.;
const BIO_H_MIN: f32 = 60.;
const BIO_H_MAX: f32 = 4000.;
const BIO_FADE_H: f32 = 40.;
/// Where the height sliders end. A typed value can go higher, up to the setting's maximum.
const BIO_H_SLIDER_MAX: f32 = 1000.;
const HEADER_H_SLIDER_MAX: f32 = 1000.;

const BACKGROUND_OPACITY_DEFAULT: f32 = 40.;

const HEADER_FADE_SECS: f32 = 0.8;

const CYCLE_TICK: Duration = Duration::from_secs(1);

const TRACK_ACTIONS_W: f32 = 36.;
const TRACK_SLIDE_SECS: f32 = 0.15;

const TOP_TRACK_COUNTS: [usize; 3] = [3, 5, 10];

const CYCLE_INTERVALS: [u64; 5] = [5, 10, 20, 30, 60];

#[derive(Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct BiographyConfig {
    #[serde(flatten)]
    pub chrome: PanelChrome,
    pub source: TrackSource,
    pub name_source: NameSource,
    /// Renaming it breaks saved layouts.
    pub portrait: bool,
    pub header_aspect: bool,
    pub header_fill: bool,
    pub header_blur: bool,
    pub header_height: f32,
    pub header_overlay: bool,
    pub header_banner: bool,
    pub header_fanart: bool,
    pub cycle: bool,
    pub cycle_secs: u64,
    pub background: bool,
    pub background_opacity: f32,
    pub profile: bool,
    pub flag: bool,
    pub stats: bool,
    pub tags: bool,
    /// Caps a long biography at `bio_height`, with a button that shows the rest.
    #[serde(skip_serializing_if = "is_false")]
    pub limit_bio: bool,
    #[serde(skip_serializing_if = "is_default_bio_height")]
    pub bio_height: f32,
    /// Sizes the biography box to the panel's spare height, at least `bio_height`. Overrides
    /// `limit_bio`.
    #[serde(skip_serializing_if = "is_false")]
    pub bio_fill: bool,
    pub top_tracks: bool,
    pub top_tracks_count: usize,
    pub similar: bool,
    /// With no track, no artist tag or nothing found the panel asks for no room, so a Group
    /// closes up around it.
    #[serde(skip_serializing_if = "is_false")]
    pub hide_empty: bool,
}

fn is_false(flag: &bool) -> bool {
    !*flag
}

fn is_default_bio_height(height: &f32) -> bool {
    *height == BIO_H_DEFAULT
}

impl Default for BiographyConfig {
    fn default() -> Self {
        BiographyConfig {
            chrome: PanelChrome::default(),
            source: TrackSource::default(),
            name_source: NameSource::Artist,
            portrait: true,
            header_aspect: true,
            header_fill: false,
            header_blur: true,
            header_height: HEADER_H_DEFAULT,
            header_overlay: true,
            header_banner: false,
            header_fanart: true,
            cycle: true,
            cycle_secs: 10,
            background: false,
            background_opacity: BACKGROUND_OPACITY_DEFAULT,
            profile: true,
            flag: true,
            stats: true,
            tags: true,
            limit_bio: false,
            bio_height: BIO_H_DEFAULT,
            bio_fill: false,
            top_tracks: true,
            top_tracks_count: 5,
            similar: true,
            hide_empty: false,
        }
    }
}

pub fn builtin_presets() -> Vec<(&'static str, BiographyConfig)> {
    vec![
        (
            "biography-preset-reader",
            BiographyConfig {
                portrait: false,
                cycle: false,
                profile: false,
                stats: false,
                tags: false,
                top_tracks: false,
                similar: false,
                ..BiographyConfig::default()
            },
        ),
        (
            "biography-preset-poster",
            BiographyConfig {
                header_aspect: false,
                header_blur: false,
                header_height: 360.,
                cycle_secs: 20,
                background: true,
                background_opacity: 60.,
                stats: false,
                top_tracks: false,
                ..BiographyConfig::default()
            },
        ),
        (
            "biography-preset-discover",
            BiographyConfig {
                header_aspect: false,
                header_height: 120.,
                cycle: false,
                profile: false,
                stats: false,
                top_tracks_count: 10,
                ..BiographyConfig::default()
            },
        ),
        (
            "biography-preset-compact",
            BiographyConfig {
                header_aspect: false,
                header_height: 80.,
                header_fanart: false,
                cycle: false,
                flag: false,
                stats: false,
                top_tracks_count: 3,
                similar: false,
                ..BiographyConfig::default()
            },
        ),
    ]
}

#[derive(Clone)]
struct Unheld {
    key: String,
    artist: String,
    title: String,
}

#[derive(Clone)]
enum Finding {
    Searching,
    Missed(SharedString),
}

#[derive(Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum NameSource {
    Artist,
    AlbumArtist,
}

/// A top track row's buttons on their way in or out.
#[derive(Clone, Copy)]
struct Slide {
    from: f32,
    open: bool,
    at: Instant,
}

impl Slide {
    /// How far the buttons are out, from 0 to 1.
    fn shown(&self) -> f32 {
        let u = rox_core::settings::motion_progress(self.at, TRACK_SLIDE_SECS);
        let eased = u * u * (3.0 - 2.0 * u);
        let to = if self.open { 1. } else { 0. };

        self.from + (to - self.from) * eased
    }

    fn moving(&self) -> bool {
        rox_core::settings::motion_progress(self.at, TRACK_SLIDE_SECS) < 1.0
    }
}

pub struct BiographyPanel {
    state: AppState,
    config: BiographyConfig,
    artist: Option<(TrackKey, u64, Vec<String>)>,
    credits_stale: bool,
    pick: usize,
    trail: Vec<String>,
    known_acts: Option<Arc<HashSet<String>>>,
    held: Option<Arc<HashMap<String, (FilterField, String)>>>,
    loaded: Option<(String, Option<Artist>)>,
    pending: Option<String>,
    /// The last lookup had no Last.fm key to use.
    keyless: bool,
    error: Option<(String, SharedString)>,
    blank: bool,
    resolved: ResolvedTrack,
    generation: u64,
    header_ix: usize,
    fade: Option<(SizedImage, Instant)>,
    advanced_at: Instant,
    matches: Option<(String, Vec<Option<i64>>)>,
    finding: Option<(String, String, Finding)>,
    finding_gen: u64,
    picker: Picker,
    menu_row: Option<Result<i64, Unheld>>,
    /// Top track rows the pointer has been over, by position.
    slides: HashMap<usize, Slide>,
    scroll: ScrollHandle,
    bio_scroll: ScrollHandle,
    /// The artist whose text is in the box. A new artist starts collapsed, at the top.
    bio_key: String,
    bio_expanded: bool,
    /// Whether the text was taller than the box at the last paint.
    bio_overflows: bool,
    /// The text's height at the last paint. A filling box never grows past it.
    bio_text_h: Option<Pixels>,
    focus: FocusHandle,
    opacity_scrub: ScrubState,
    value_edit: panel::ValueEdit,
    header_height_scrub: ScrubState,
    bio_height_scrub: ScrubState,
    tab_panel: Option<WeakEntity<TabPanel>>,
    _player_changed: Subscription,
    _selection_changed: Subscription,
    _library_changed: Subscription,
    _retire_on_drop: Subscription,
}

impl BiographyPanel {
    pub fn new(state: AppState, config: BiographyConfig, cx: &mut Context<Self>) -> Self {
        let _player_changed = {
            let mut last = {
                let player = state.player.read(cx);
                (player.view(), player.title_rev())
            };
            cx.observe(&state.player, move |_: &mut Self, player, cx| {
                let now = {
                    let player = player.read(cx);
                    (player.view(), player.title_rev())
                };
                if now != last {
                    last = now;
                    cx.notify();
                }
            })
        };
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
                this.credits_stale = true;
                this.known_acts = None;
                this.held = None;
                this.matches = None;
                cx.notify();
            },
        );

        let _retire_on_drop = cx.on_release(|this, cx| {
            this.fade = None;
            let old = this.loaded.take().and_then(|(_, a)| a);
            this.retire(old, cx);
        });
        cx.spawn(async move |view, cx| {
            loop {
                cx.background_executor().timer(CYCLE_TICK).await;
                if view.update(cx, |this, cx| this.tick(cx)).is_err() {
                    break;
                }
            }
        })
        .detach();
        BiographyPanel {
            state,
            config,
            artist: None,
            credits_stale: false,
            pick: 0,
            trail: Vec::new(),
            known_acts: None,
            held: None,
            loaded: None,
            pending: None,
            keyless: false,
            error: None,
            blank: true,
            resolved: ResolvedTrack::default(),
            generation: 0,
            header_ix: 0,
            fade: None,
            advanced_at: Instant::now(),
            matches: None,
            finding: None,
            finding_gen: 0,
            picker: Picker::default(),
            menu_row: None,
            slides: HashMap::new(),
            scroll: ScrollHandle::default(),
            bio_scroll: ScrollHandle::default(),
            bio_key: String::new(),
            bio_expanded: false,
            bio_overflows: false,
            bio_text_h: None,
            focus: cx.focus_handle().tab_stop(true),
            opacity_scrub: ScrubState::default(),
            value_edit: panel::ValueEdit::default(),
            header_height_scrub: ScrubState::default(),
            bio_height_scrub: ScrubState::default(),
            tab_panel: None,
            _player_changed,
            _selection_changed,
            _library_changed,
            _retire_on_drop,
        }
    }

    fn credits_for(&mut self, key: &TrackKey, cx: &App) -> Vec<String> {
        let rev = self.live_rev(key, cx);
        let turned = self.artist.as_ref().map(|(k, r, _)| (k, *r)) != Some((key, rev));
        if turned || self.credits_stale {
            let known = self.known_acts(cx);
            let names = self
                .live_meta(key, cx)
                .map(|meta| {
                    let (first, second) = match self.config.name_source {
                        NameSource::Artist => (meta.artist, meta.album_artist),
                        NameSource::AlbumArtist => (meta.album_artist, meta.artist),
                    };
                    let is_known = |name: &str| known.contains(&fold_name(name));
                    let names = credits(&first, &is_known);
                    if names.is_empty() {
                        credits(&second, &is_known)
                    } else {
                        names
                    }
                })
                .unwrap_or_default();
            self.artist = Some((key.clone(), rev, names));
            self.credits_stale = false;
            if turned {
                self.pick = 0;
                self.trail.clear();
            }
        }
        self.artist
            .as_ref()
            .map(|(.., names)| names.clone())
            .unwrap_or_default()
    }

    fn live_rev(&self, key: &TrackKey, cx: &App) -> u64 {
        let player = self.state.player.read(cx);
        match player.now_playing() {
            Some(now) if now.live && now.key == *key => player.title_rev().unwrap_or(0),
            _ => 0,
        }
    }

    fn live_meta(&self, key: &TrackKey, cx: &App) -> Option<rox_library::store::TrackMeta> {
        let row = self.state.library.read(cx).meta_for_key(key);
        let player = self.state.player.read(cx);
        match player.now_playing() {
            Some(now) if now.key == *key => player.live_over(row),
            _ => row,
        }
    }

    fn known_acts(&mut self, cx: &App) -> Arc<HashSet<String>> {
        if let Some(known) = &self.known_acts {
            return known.clone();
        }
        let library = self.state.library.read(cx);
        let known: HashSet<String> = library
            .projection()
            .map(|projection| {
                projection
                    .album_artists
                    .strings
                    .iter()
                    .filter(|name| !name.is_empty())
                    .map(|name| fold_name(name))
                    .collect()
            })
            .unwrap_or_default();
        let known = Arc::new(known);
        self.known_acts = Some(known.clone());
        known
    }

    fn picked(&self) -> String {
        self.artist
            .as_ref()
            .and_then(|(.., names)| names.get(self.pick).or_else(|| names.first()))
            .cloned()
            .unwrap_or_default()
    }

    fn shown(&self) -> String {
        self.trail.last().cloned().unwrap_or_else(|| self.picked())
    }

    fn browse(&mut self, name: String, cx: &mut Context<Self>) {
        if let Some(at) = self.trail.iter().position(|n| *n == name) {
            self.trail.truncate(at + 1);
        } else if fold_name(&name) == fold_name(&self.picked()) {
            self.trail.clear();
        } else {
            self.trail.push(name);
        }
        cx.notify();
    }

    fn held(&mut self, cx: &App) -> Arc<HashMap<String, (FilterField, String)>> {
        if let Some(held) = &self.held {
            return held.clone();
        }

        let library = self.state.library.read(cx);
        let held = library
            .projection()
            .map(|projection| {
                let artists = (FilterField::Artist, projection.artists.strings.as_slice());
                let album_artists = (
                    FilterField::AlbumArtist,
                    projection.album_artists.strings.as_slice(),
                );
                match self.config.name_source {
                    NameSource::Artist => held_index([artists, album_artists]),
                    NameSource::AlbumArtist => held_index([album_artists, artists]),
                }
            })
            .unwrap_or_default();
        let held = Arc::new(held);
        self.held = Some(held.clone());
        held
    }

    fn ensure_loaded(&mut self, name: &str, force: bool, cx: &mut Context<Self>) {
        let key = providers::normalize(name);
        if !force
            && (self.loaded.as_ref().is_some_and(|(k, _)| *k == key)
                || self.pending.as_deref() == Some(&key)
                || self.error.as_ref().is_some_and(|(k, _)| *k == key))
        {
            return;
        }
        self.pending = Some(key.clone());
        self.error = None;
        self.generation += 1;
        let generation = self.generation;
        let name = name.to_string();
        cx.spawn(async move |this, cx| {
            let (result, keyless) = cx
                .background_executor()
                .spawn({
                    let name = name.clone();
                    async move {
                        let found = artists::get(&name, force);
                        let keyless = matches!(found, Ok(None)) && !providers::lastfm::has_key();
                        (found, keyless)
                    }
                })
                .await;
            this.update(cx, |this, cx| {
                if this.generation != generation {
                    return;
                }
                this.pending = None;
                this.keyless = keyless;
                match result {
                    Ok(artist) => {
                        this.header_ix = 0;
                        this.fade = None;
                        this.advanced_at = Instant::now();
                        this.matches = None;
                        this.slides.clear();
                        let old = this.loaded.take().and_then(|(_, a)| a);
                        this.loaded = Some((key, artist));
                        this.retire(old, cx);
                    }
                    Err(e) => {
                        log::warn!("biography: {name}: {e}");
                        this.error = Some((key, format!("Couldn't load {name}: {e}").into()))
                    }
                }
                this.scroll.set_offset(point(px(0.), px(0.)));
                cx.notify();
            })
            .ok();
        })
        .detach();
    }

    /// gpui's asset cache never evicts, so without this every artist viewed leaks its images.
    fn retire(&self, old: Option<Artist>, cx: &mut App) {
        let Some(old) = old else { return };
        let kept = self
            .loaded
            .as_ref()
            .and_then(|(_, artist)| artist.as_ref())
            .map(Artist::images)
            .unwrap_or_default();
        for image in old.images() {
            if !kept.iter().any(|keep| keep.id() == image.id()) {
                image.remove_asset(cx);
            }
        }
    }

    fn refresh(&mut self, cx: &mut Context<Self>) {
        let name = self.shown();
        if name.is_empty() {
            return;
        }
        self.ensure_loaded(&name, true, cx);
        cx.notify();
    }

    fn headers(&self, artist: &Artist) -> Vec<SizedImage> {
        let mut list = Vec::new();
        if self.config.header_banner {
            list.extend(artist.banner.clone());
        }
        if self.config.header_fanart {
            list.extend(artist.fanarts.iter().cloned());
        }
        if list.is_empty() {
            list.extend(artist.portrait.clone());
        } else if !self.config.cycle {
            list.truncate(1);
        }
        list
    }

    fn tick(&mut self, cx: &mut Context<Self>) {
        if !self.config.cycle || self.advanced_at.elapsed().as_secs() < self.config.cycle_secs {
            return;
        }
        self.step(1, cx);
    }

    fn step(&mut self, delta: isize, cx: &mut Context<Self>) {
        let Some((_, Some(artist))) = &self.loaded else {
            return;
        };
        let headers = self.headers(artist);
        if headers.len() < 2 {
            return;
        }
        let len = headers.len();
        let from = headers[self.header_ix % len].clone();
        self.header_ix = (self.header_ix % len)
            .wrapping_add_signed(delta)
            .rem_euclid(len);
        self.fade = Some((from, Instant::now()));
        self.advanced_at = Instant::now();
        cx.notify();
    }

    /// The `bio_height` slider, shared by the fill and limit rows.
    fn bio_height_slider(&self, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        settings_ui::scalar(
            &self.bio_height_scrub,
            &self.value_edit,
            self.config.bio_height,
            settings_ui::span(BIO_H_MIN, BIO_H_SLIDER_MAX, "px").typed_to(BIO_H_MAX),
            |this: &mut Self, value, cx| {
                this.config.bio_height = value.round().clamp(BIO_H_MIN, BIO_H_MAX);
                cx.notify();
            },
            cx,
        )
    }

    /// The biography text, in full or in a shortened box with a Show More button.
    fn bio(
        &mut self,
        content: Div,
        key: &str,
        text: TextView,
        over_image: bool,
        cx: &mut Context<Self>,
    ) -> Div {
        let block = div().mt(tokens::SPACE_XS).text_color(palette::text());
        if !self.config.limit_bio && !self.config.bio_fill {
            return content.child(block.child(text));
        }
        if self.bio_key != key {
            self.bio_key = key.to_string();
            self.bio_expanded = false;
            self.bio_overflows = false;
            self.bio_text_h = None;
            self.bio_scroll.set_offset(point(px(0.), px(0.)));
        }
        let height = px(self.config.bio_height.clamp(BIO_H_MIN, BIO_H_MAX));
        let expanded = self.bio_expanded;
        let fill = self.config.bio_fill && !expanded;
        let entity = cx.entity();
        let scroll = self.bio_scroll.clone();
        let measured = self.bio_scroll.clone();
        // An expanded box grows with its text, so check whether the sheet still scrolls
        // instead.
        let sheet = (self.config.bio_fill && expanded).then(|| self.scroll.clone());
        let text_box = div()
            .id("biography-bio-box")
            .w_full()
            .when(fill, |d| d.absolute().inset_0())
            .when(!expanded, |d| {
                d.when(!fill, |d| d.max_h(height))
                    .overflow_y_scroll()
                    .track_scroll(&self.bio_scroll)
                    // The sheet scrolls too, so keep the wheel here until the box reaches its
                    // end.
                    .on_scroll_wheel(move |event, window, cx| {
                        let delta = event.delta.pixel_delta(window.line_height()).y;
                        let max = scroll.max_offset().height;
                        if keeps_wheel(scroll.offset().y, delta, max) {
                            cx.stop_propagation();
                        }
                    })
            })
            .child(
                div()
                    .on_children_prepainted(move |bounds, _, cx| {
                        let Some(text) = bounds.first() else { return };
                        let text_h = text.size.height;
                        // A filling box's height comes from layout, not the setting.
                        let box_h = if fill {
                            measured.bounds().size.height
                        } else {
                            height
                        };
                        let overflows = text_h > box_h + px(0.5);
                        let entity = entity.clone();
                        let sheet = sheet.clone();
                        cx.defer(move |cx| {
                            entity.update(cx, |this, cx| {
                                // If the panel now fits all the text, there's nothing to
                                // collapse, so reset to hide the button.
                                if sheet.is_some_and(|sheet| sheet_fits(&sheet)) {
                                    this.bio_expanded = false;
                                    cx.notify();
                                }
                                if this.bio_overflows != overflows
                                    || this.bio_text_h != Some(text_h)
                                {
                                    this.bio_overflows = overflows;
                                    this.bio_text_h = Some(text_h);
                                    cx.notify();
                                }
                            });
                        });
                    })
                    .child(text),
            );
        let overflows = self.bio_overflows;
        let holder = if fill {
            fill_box(height, self.bio_text_h)
        } else {
            div().relative()
        };
        // Fade the last lines while there's more below. The fade is panel color painted over
        // the text, so skip it over an image or see-through surface, where it shows as a solid
        // band.
        let fades = !over_image && palette::surfaces_opaque();
        let max = self.bio_scroll.max_offset().height;
        let at_end = at_end(self.bio_scroll.offset().y, max);
        let base = palette::bg_root();
        let holder = holder
            .mt(tokens::SPACE_XS)
            .text_color(palette::text())
            .child(text_box)
            .when(fades && overflows && !expanded && !at_end, |d| {
                d.child(
                    div()
                        .absolute()
                        .left_0()
                        .right_0()
                        // Overlap by a pixel: the box height can be fractional, and rounding
                        // can leave a line of text uncovered.
                        .bottom(px(-1.))
                        .h(px(BIO_FADE_H + 1.))
                        .bg(linear_gradient(
                            0.0,
                            linear_color_stop(base, 0.0),
                            linear_color_stop(scrim(base, 0), 1.0),
                        )),
                )
            })
            .when(overflows && !expanded, |d| {
                d.child(
                    div()
                        .absolute()
                        .inset_0()
                        .child(Scrollbar::vertical(&self.bio_scroll)),
                )
            });
        // Add both directly to the sheet's column, so a filling box can take its spare height.
        content.child(holder).when(overflows, |d| {
            let (label, icon) = if expanded {
                (rox_i18n::t!("biography-show-less"), icons::CHEVRON_UP)
            } else {
                (rox_i18n::t!("biography-show-more"), icons::CHEVRON_DOWN)
            };
            // Hide the button once the box is scrolled to its end. It keeps its space, so
            // nothing moves under the pointer.
            d.child(
                div()
                    .flex()
                    .justify_center()
                    .when(!expanded && at_end, |d| d.invisible())
                    .child(
                        settings_ui::small_button(
                            label,
                            icon,
                            false,
                            cx.listener(|this, _, _, cx| {
                                this.bio_expanded = !this.bio_expanded;
                                this.bio_scroll.set_offset(point(px(0.), px(0.)));
                                cx.notify();
                            }),
                        )
                        .keyed("biography-bio-more"),
                    ),
            )
        })
    }

    fn matches_for(
        &mut self,
        key: &str,
        lastfm_name: &str,
        tracks: &[TopTrack],
        cx: &App,
    ) -> Vec<Option<i64>> {
        if let Some((k, matches)) = &self.matches
            && k == key
        {
            return matches.clone();
        }
        let fold = |text: &str| providers::normalize(&rox_library::fold::fold(text));
        let mut names: Vec<String> = vec![fold(lastfm_name)];
        let shown = fold(&self.shown());
        if !names.contains(&shown) {
            names.push(shown);
        }
        names.retain(|name| !name.is_empty());
        let titles: Vec<String> = tracks.iter().map(|track| fold(&track.name)).collect();
        let mut matches: Vec<Option<i64>> = vec![None; tracks.len()];
        let known = self.known_acts(cx);
        let is_known = |name: &str| known.contains(&fold_name(name));
        let library = self.state.library.read(cx);
        if let Some(projection) = library.projection() {
            let mut open = titles.iter().filter(|t| !t.is_empty()).count();
            for row in 0..projection.len() as u32 {
                if open == 0 {
                    break;
                }
                if projection.is_dead(row) {
                    continue;
                }
                let view = projection.resolve(row);
                let by_this_artist = credits(view.artist, &is_known)
                    .iter()
                    .chain(credits(view.album_artist, &is_known).iter())
                    .any(|credit| names.contains(&fold(credit)));
                if !by_this_artist {
                    continue;
                }
                let title = fold(view.title);
                if title.is_empty() {
                    continue;
                }
                for (i, wanted) in titles.iter().enumerate() {
                    if matches[i].is_none() && *wanted == title {
                        matches[i] = Some(projection.db_id[row as usize]);
                        open -= 1;
                    }
                }
            }
        }
        self.matches = Some((key.to_string(), matches.clone()));
        matches
    }

    fn select(&mut self, id: i64, cx: &mut Context<Self>) {
        let source = cx.entity_id();
        self.state
            .selection
            .update(cx, |selection, cx| selection.set(vec![id], source, cx));
        cx.notify();
    }

    fn play(&mut self, id: i64, queue: bool, cx: &mut Context<Self>) {
        if queue {
            panel::queue_tracks(&self.state, &[id], false, cx);
            return;
        }

        let Ok(keys) = self.state.library.read(cx).keys_for(&[id]) else {
            return;
        };
        if keys.is_empty() {
            return;
        }
        self.state
            .player
            .update(cx, |player, cx| player.play_now(keys, cx));
    }

    fn play_unheld(
        &mut self,
        wanted: Unheld,
        picked: Option<String>,
        queue: bool,
        window: Option<&mut Window>,
        cx: &mut Context<Self>,
    ) {
        let missed = |this: &mut Self, wanted: Unheld, message, cx: &mut Context<Self>| {
            this.finding = Some((wanted.key, wanted.title, Finding::Missed(message)));
            cx.notify();
        };

        let (source, label) = match (unknown_play::lookup(picked), window) {
            (Lookup::Ready(source, label), _) => (source, label),

            (Lookup::Ask, Some(window)) => {
                let pick = move |this: &mut Self, source, cx: &mut Context<Self>| {
                    this.play_unheld(wanted.clone(), Some(source), queue, None, cx);
                };
                Picker::ask(|this: &mut Self| &mut this.picker, pick, self, window, cx);
                return;
            }

            (Lookup::Ask, None) => {
                return missed(self, wanted, rox_i18n::t!("history-pick-plugin"), cx);
            }

            (Lookup::Missing, _) => {
                return missed(self, wanted, rox_i18n::t!("history-no-plugins"), cx);
            }
        };

        let Unheld { key, artist, title } = wanted;
        self.finding_gen += 1;
        let generation = self.finding_gen;
        self.finding = Some((key.clone(), title.clone(), Finding::Searching));
        cx.notify();

        let library = self.state.library.clone();
        let found = plugins::find_track(library, &source, artist, title.clone(), cx);
        cx.spawn(async move |this, cx| {
            let found = found.await;
            this.update(cx, |this, cx| {
                if this.finding_gen != generation {
                    return;
                }

                let message = match found {
                    Ok(Some(track)) => {
                        this.state.player.update(cx, |player, cx| {
                            if queue {
                                player.enqueue(vec![track], cx);
                            } else {
                                player.play_now(vec![track], cx);
                            }
                        });
                        None
                    }

                    Ok(None) => Some(rox_i18n::t!(
                        "history-not-found",
                        source = label,
                        title = title.clone()
                    )),

                    Err(reason) => Some(rox_i18n::t!(
                        "history-find-failed",
                        source = label,
                        reason = reason
                    )),
                };
                this.finding = message.map(|message| (key, title, Finding::Missed(message)));
                cx.notify();
            })
            .ok();
        })
        .detach();
    }

    fn play_from_menu(
        &self,
        menu: PopupMenu,
        wanted: Unheld,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> PopupMenu {
        unknown_play::play_from_menu(
            menu,
            cx.entity(),
            move |this, source, cx| this.play_unheld(wanted.clone(), Some(source), false, None, cx),
            window,
            cx,
        )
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

        let entity = cx.entity();
        let toggle =
            |menu: PopupMenu, label: SharedString, checked, set: fn(&mut BiographyConfig)| {
                let weak = entity.downgrade();
                menu.item(
                    PopupMenuItem::new(label)
                        .checked(checked)
                        .on_click(move |_, _, cx| {
                            let Some(this) = weak.upgrade() else { return };
                            this.update(cx, |this, cx| {
                                set(&mut this.config);
                                cx.notify();
                            });
                        }),
                )
            };
        let menu = toggle(
            menu,
            rox_i18n::t!("biography-header-image"),
            self.config.portrait,
            |c| c.portrait = !c.portrait,
        );
        let menu = toggle(
            menu,
            rox_i18n::t!("biography-keep-aspect"),
            self.config.header_aspect,
            |c| c.header_aspect = !c.header_aspect,
        );
        let menu = toggle(
            menu,
            rox_i18n::t!("biography-fill-width"),
            self.config.header_fill,
            |c| c.header_fill = !c.header_fill,
        );
        let menu = toggle(
            menu,
            rox_i18n::t!("biography-cycle"),
            self.config.cycle,
            |c| c.cycle = !c.cycle,
        );
        let menu = toggle(
            menu,
            rox_i18n::t!("biography-background"),
            self.config.background,
            |c| c.background = !c.background,
        );
        let weak = cx.entity().downgrade();
        menu.separator().item(
            PopupMenuItem::new(rox_i18n::t!("biography-refresh"))
                .icon(Icon::default().path(icons::REFRESH_CW))
                .on_click(move |_, _, cx| {
                    let Some(this) = weak.upgrade() else { return };
                    this.update(cx, |this, cx| this.refresh(cx));
                }),
        )
    }
}

impl PanelSettings for BiographyPanel {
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
        &[("Content", icons::USER)]
    }

    fn page_body(
        &mut self,
        _page: &'static str,
        q: &Query,
        _window: &mut Window,
        cx: &mut Context<Self>,
    ) -> PageBody {
        let limit_bio = self.config.limit_bio;
        let bio_fill = self.config.bio_fill;

        fn flag<'a>(
            rows: Rows<'a>,
            label: &'static str,
            on: bool,
            set: fn(&mut BiographyConfig, bool),
            cx: &mut Context<BiographyPanel>,
        ) -> Rows<'a> {
            rows.keyed(
                label,
                &[],
                panel::toggle(
                    on,
                    move |this: &mut BiographyPanel, on, cx| {
                        set(&mut this.config, on);
                        cx.notify();
                    },
                    cx,
                ),
            )
        }
        let intervals: Vec<(SharedString, u64)> = CYCLE_INTERVALS
            .iter()
            .map(|secs| {
                (
                    rox_i18n::t!("biography-seconds", count = secs.to_string()),
                    *secs,
                )
            })
            .collect();
        let counts: Vec<(SharedString, usize)> = TOP_TRACK_COUNTS
            .iter()
            .map(|n| (SharedString::from(n.to_string()), *n))
            .collect();
        let header_aspect = self.config.header_aspect;
        let header_fill = self.config.header_fill;
        let cycle = self.config.cycle;
        let background = self.config.background;
        let profile = self.config.profile;
        let top_tracks = self.config.top_tracks;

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
                "biography-name-source",
                &["artist", "album artist"],
                panel::choices_shared(
                    &[
                        (rox_i18n::t!("head-piece-artist"), NameSource::Artist),
                        (
                            rox_i18n::t!("filter-field-album-artist"),
                            NameSource::AlbumArtist,
                        ),
                    ],
                    self.config.name_source,
                    |this: &mut Self, name_source, cx| {
                        this.config.name_source = name_source;
                        this.artist = None;
                        this.held = None;
                        cx.notify();
                    },
                    cx,
                ),
            );

            let rows = rows.keyed(
                "biography-hide-empty",
                &[
                    "empty",
                    "fold",
                    "collapse",
                    "no biography",
                    "not found",
                    "room",
                ],
                panel::toggle(
                    self.config.hide_empty,
                    |this: &mut Self, on, cx| {
                        this.config.hide_empty = on;
                        cx.notify();
                    },
                    cx,
                ),
            );

            let rows = flag(
                rows,
                "biography-header-image",
                self.config.portrait,
                |c, on| c.portrait = on,
                cx,
            );
            let rows = flag(
                rows,
                "biography-keep-aspect",
                self.config.header_aspect,
                |c, on| c.header_aspect = on,
                cx,
            );

            let rows = rows.when(header_aspect, |rows| {
                flag(
                    rows,
                    "biography-fill-width",
                    self.config.header_fill,
                    |c, on| c.header_fill = on,
                    cx,
                )
            });

            let rows = rows.when(!header_aspect, |rows| {
                flag(
                    rows,
                    "biography-header-blur",
                    self.config.header_blur,
                    |c, on| c.header_blur = on,
                    cx,
                )
            });

            let rows = rows.when(!(header_aspect && header_fill), |rows| {
                rows.keyed(
                    "biography-header-height",
                    &["size", "px"],
                    settings_ui::scalar(
                        &self.header_height_scrub,
                        &self.value_edit,
                        self.config.header_height,
                        settings_ui::span(HEADER_H_MIN, HEADER_H_SLIDER_MAX, "px")
                            .typed_to(HEADER_H_MAX),
                        |this: &mut Self, value, cx| {
                            this.config.header_height =
                                value.round().clamp(HEADER_H_MIN, HEADER_H_MAX);
                            cx.notify();
                        },
                        cx,
                    ),
                )
            });

            let rows = flag(
                rows,
                "biography-header-overlay",
                self.config.header_overlay,
                |c, on| c.header_overlay = on,
                cx,
            );
            let rows = flag(
                rows,
                "biography-header-banner",
                self.config.header_banner,
                |c, on| c.header_banner = on,
                cx,
            );
            let rows = flag(
                rows,
                "biography-header-fanart",
                self.config.header_fanart,
                |c, on| c.header_fanart = on,
                cx,
            );
            let rows = flag(
                rows,
                "biography-cycle",
                self.config.cycle,
                |c, on| c.cycle = on,
                cx,
            );

            let rows = rows.when(cycle, |rows| {
                rows.keyed(
                    "biography-cycle-interval",
                    &["seconds", "timer"],
                    panel::choices_shared(
                        &intervals,
                        self.config.cycle_secs,
                        |this: &mut Self, secs, cx| {
                            this.config.cycle_secs = secs;
                            cx.notify();
                        },
                        cx,
                    ),
                )
            });

            let rows = flag(
                rows,
                "biography-background",
                self.config.background,
                |c, on| c.background = on,
                cx,
            );

            let rows = rows.when(background, |rows| {
                rows.keyed(
                    "biography-background-opacity",
                    &["fade", "dim"],
                    settings_ui::scalar(
                        &self.opacity_scrub,
                        &self.value_edit,
                        self.config.background_opacity,
                        settings_ui::span(0., 100., "%").hard(),
                        |this: &mut Self, value, cx| {
                            this.config.background_opacity = value;
                            cx.notify();
                        },
                        cx,
                    ),
                )
            });

            let rows = flag(
                rows,
                "biography-profile",
                self.config.profile,
                |c, on| c.profile = on,
                cx,
            );

            let rows = rows.when(profile, |rows| {
                flag(
                    rows,
                    "biography-flag",
                    self.config.flag,
                    |c, on| c.flag = on,
                    cx,
                )
            });

            let rows = flag(
                rows,
                "biography-stats",
                self.config.stats,
                |c, on| c.stats = on,
                cx,
            );
            let rows = flag(
                rows,
                "biography-tags",
                self.config.tags,
                |c, on| c.tags = on,
                cx,
            );

            let rows = flag(
                rows,
                "biography-bio-fill",
                bio_fill,
                |c, on| c.bio_fill = on,
                cx,
            );

            let rows = rows.when(bio_fill, |rows| {
                rows.keyed(
                    "biography-min-height",
                    &["size", "px"],
                    self.bio_height_slider(cx),
                )
            });

            let rows = rows.when(!bio_fill, |rows| {
                let slider = limit_bio.then(|| self.bio_height_slider(cx));
                rows.keyed(
                    "biography-limit-bio",
                    &["size", "px"],
                    div()
                        .flex()
                        .flex_row()
                        .items_center()
                        .gap(tokens::SPACE_SM)
                        .children(slider)
                        .child(panel::toggle(
                            limit_bio,
                            |this: &mut Self, on, cx| {
                                this.config.limit_bio = on;
                                cx.notify();
                            },
                            cx,
                        )),
                )
            });

            let rows = flag(
                rows,
                "biography-top-tracks",
                self.config.top_tracks,
                |c, on| c.top_tracks = on,
                cx,
            );

            let rows = rows.when(top_tracks, |rows| {
                rows.keyed(
                    "biography-top-tracks-count",
                    &["count", "how many"],
                    panel::choices_shared(
                        &counts,
                        self.config.top_tracks_count,
                        |this: &mut Self, n, cx| {
                            this.config.top_tracks_count = n;
                            cx.notify();
                        },
                        cx,
                    ),
                )
            });

            flag(
                rows,
                "biography-similar-artists",
                self.config.similar,
                |c, on| c.similar = on,
                cx,
            )
        }))
    }
}

impl EventEmitter<PanelEvent> for BiographyPanel {}

impl Focusable for BiographyPanel {
    fn focus_handle(&self, _cx: &App) -> FocusHandle {
        self.focus.clone()
    }
}

impl Panel for BiographyPanel {
    fn panel_name(&self) -> &'static str {
        "biography"
    }

    rox_panel_api::opens_settings!();

    fn title(&mut self, _window: &mut Window, _cx: &mut Context<Self>) -> impl IntoElement {
        panel::title_text(
            self.config.chrome.title.as_deref(),
            rox_i18n::t!("biography-title"),
        )
    }

    fn tab_name(&self, _cx: &App) -> Option<SharedString> {
        self.config.chrome.title.clone().map(SharedString::from)
    }

    fn locked(&self, _cx: &App) -> bool {
        self.config.chrome.locked
    }

    fn max_size(&self, cx: &App) -> gpui::Size<gpui::Pixels> {
        let max = crate::panel::chrome_max_size(&self.config.chrome, self.min_size(cx));
        if self.folded_away() {
            return gpui::size(max.width, px(0.));
        }
        max
    }

    fn dump(&self, _cx: &App) -> rox_dock::PanelState {
        let mut state = rox_dock::PanelState::new(self);
        state.info = rox_dock::PanelInfo::panel(
            serde_json::to_value(&self.config).unwrap_or(serde_json::Value::Null),
        );
        state
    }

    fn inner_padding(&self, _cx: &App) -> bool {
        false
    }

    fn min_size(&self, _cx: &App) -> gpui::Size<gpui::Pixels> {
        let min = crate::panel::chrome_min_size(
            &self.config.chrome,
            gpui::size(
                rox_dock::resizable::PANEL_MIN_SIZE,
                rox_dock::resizable::PANEL_MIN_SIZE,
            ),
        );
        if self.folded_away() {
            return gpui::size(min.width, px(0.));
        }
        min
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
                BiographyPanel::new(state, config, cx)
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

impl Render for BiographyPanel {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let chrome = self.config.chrome.clone();

        let focus = self.focus.clone();
        panel::themed(&chrome, || self.body(window, cx).track_focus(&focus))
    }
}

impl BiographyPanel {
    fn body(&mut self, window: &mut Window, cx: &mut Context<Self>) -> Div {
        let content = self.content(window, cx).capture_any_mouse_down(cx.listener(
            |this, event: &MouseDownEvent, _, _| {
                if event.button == MouseButton::Right {
                    this.menu_row = None;
                }
            },
        ));

        let weak = cx.entity().downgrade();
        div()
            .size_full()
            .children(self.picker.overlay(window))
            .child(content.context_menu(move |menu, window, cx| {
                let Some(this) = weak.upgrade() else {
                    return menu;
                };

                let wanted = this.read(cx).menu_row.clone();
                this.update(cx, |this, cx| match wanted {
                    Some(Ok(id)) => {
                        let panel = cx.entity().downgrade();
                        let menu = panel::track_actions(
                            menu,
                            this.state.clone(),
                            vec![id],
                            rox_i18n::t!("library-play"),
                            window,
                            cx,
                            move |_, cx| {
                                if let Some(this) = panel.upgrade() {
                                    this.update(cx, |this, cx| this.play(id, false, cx));
                                }
                            },
                        );
                        this.dropdown_menu(menu.separator(), window, cx)
                    }

                    Some(Err(wanted)) => {
                        let menu = this.play_from_menu(menu, wanted, window, cx);
                        this.dropdown_menu(menu.separator(), window, cx)
                    }

                    None => this.dropdown_menu(menu, window, cx),
                })
            }))
    }

    fn content(&mut self, window: &mut Window, cx: &mut Context<Self>) -> Div {
        let root = div().size_full().bg(palette::bg_root());
        let Some(key) = self.resolved.get(self.config.source, &self.state, cx) else {
            self.set_blank(true, cx);
            return root.child(quiet(rox_i18n::t!("content-no-track")));
        };
        let names = self.credits_for(&key, cx);
        let name = self.shown();
        if name.is_empty() {
            self.set_blank(true, cx);
            return root.child(quiet(rox_i18n::t!("biography-no-artist-tag")));
        }
        self.ensure_loaded(&name, false, cx);
        let key = providers::normalize(&name);

        // A name the user clicked to stays open when it has nothing, so the chips back stay
        // in reach.
        let chosen = self.pick != 0 || !self.trail.is_empty();

        let trail = self.trail.clone();
        let picker = (names.len() > 1 || !trail.is_empty()).then(|| {
            let pick = self.pick.min(names.len().saturating_sub(1));
            let browsing = !trail.is_empty();
            let mut row = div()
                .flex()
                .flex_row()
                .flex_wrap()
                .items_center()
                .gap(tokens::SPACE_XS)
                .p(tokens::SPACE_SM)
                .children(names.iter().enumerate().map(|(i, credit)| {
                    let picked = i == pick && !browsing;
                    chip(credit.clone())
                        .id(("biography-credit", i))
                        .cursor_pointer()
                        .when(picked, |d| {
                            d.bg(palette::accent())
                                .text_color(palette::text_on_accent())
                        })
                        .when(!picked, |d| d.hover(|d| d.bg(palette::bg_control_hover())))
                        .on_click(cx.listener(move |this, _, _, cx| {
                            this.pick = i;
                            this.trail.clear();
                            cx.notify();
                        }))
                }));

            for (i, name) in trail.iter().enumerate() {
                let last = i + 1 == trail.len();
                row = row
                    .child(
                        svg()
                            .path(icons::CHEVRON_RIGHT)
                            .size(px(12.))
                            .flex_none()
                            .text_color(palette::text_faint()),
                    )
                    .child(
                        chip(name.clone())
                            .id(("biography-trail", i))
                            .cursor_pointer()
                            .when(last, |d| {
                                d.bg(palette::accent())
                                    .text_color(palette::text_on_accent())
                            })
                            .when(!last, |d| d.hover(|d| d.bg(palette::bg_control_hover())))
                            .on_click(cx.listener(move |this, _, _, cx| {
                                this.trail.truncate(i + 1);
                                cx.notify();
                            })),
                    );
            }
            row
        });
        let root = root.flex().flex_col();
        let root = root.children(picker);
        match &self.loaded {
            Some((k, Some(artist))) if *k == key => {
                let artist = artist.clone();
                self.set_blank(false, cx);
                root.child(self.sheet(&artist, &key, window, cx))
            }
            Some((k, None)) if *k == key => {
                self.set_blank(!chosen, cx);
                root.child(quiet(if self.keyless {
                    rox_i18n::t!("lastfm-no-key")
                } else {
                    rox_i18n::t!("biography-not-found", name = name.clone())
                }))
            }
            _ => match &self.error {
                Some((k, error)) if *k == key => {
                    let error = error.clone();
                    self.set_blank(!chosen, cx);
                    root.child(rox_panel_api::openers::console_notice(error))
                }
                // A lookup keeps the size the last one left, so a track change doesn't open
                // and close the panel while it runs.
                _ => root.child(loading(rox_i18n::t!(
                    "biography-looking-up",
                    name = name.clone()
                ))),
            },
        }
    }

    /// A change only redraws when it moves the panel's size; the host reads the size on its
    /// next draw.
    fn set_blank(&mut self, blank: bool, cx: &mut Context<Self>) {
        if self.blank == blank {
            return;
        }

        self.blank = blank;
        if self.config.hide_empty {
            cx.notify();
        }
    }

    fn folded_away(&self) -> bool {
        self.config.hide_empty && self.blank
    }

    fn header_band(&self, ratio: f32) -> Div {
        let band = div().w_full().flex_none().overflow_hidden().relative();
        let height = self.config.header_height.clamp(HEADER_H_MIN, HEADER_H_MAX);
        if !self.config.header_aspect {
            return band.h(px(height));
        }
        let mut band = if self.config.header_fill {
            band
        } else {
            band.max_h(px(height))
        };
        band.style().aspect_ratio = Some(ratio);
        band
    }

    fn header_layer(&self, sized: &SizedImage) -> Div {
        let fit = !self.config.header_aspect && self.config.header_blur;
        let mut layer = div().absolute().inset_0();
        if fit && let Some(soft) = &sized.soft {
            layer = layer.child(
                div().absolute().inset_0().child(
                    img(soft.clone())
                        .overflow_hidden()
                        .object_fit(ObjectFit::Cover)
                        .size_full(),
                ),
            );
        }
        layer.child(
            img(sized.image.clone())
                .overflow_hidden()
                .object_fit(if fit {
                    ObjectFit::Contain
                } else {
                    ObjectFit::Cover
                })
                .size_full(),
        )
    }

    fn header(
        &mut self,
        artist: &Artist,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Option<Div> {
        if !self.config.portrait {
            return None;
        }
        let headers = self.headers(artist);
        if headers.is_empty() {
            return None;
        }
        let current = headers[self.header_ix % headers.len()].clone();

        let mut opacity = 1.0;
        let mut outgoing = None;
        if let Some((from, at)) = self.fade.clone() {
            let u = rox_core::settings::motion_progress(at, HEADER_FADE_SECS);
            if u < 1.0 {
                window.request_animation_frame();
                opacity = u * u * (3.0 - 2.0 * u);
                outgoing = Some(from);
            } else {
                self.fade = None;
            }
        }
        let mut band = self.header_band(current.ratio);
        if let Some(from) = outgoing {
            band = band.child(self.header_layer(&from));
        }
        band = band.child(self.header_layer(&current).opacity(opacity));
        if headers.len() > 1 {
            let arrow = |side: &'static str, icon: &'static str, delta: isize| {
                let base = palette::bg_root_opaque();
                div()
                    .absolute()
                    .top_1_2()
                    .mt(px(-HEADER_ARROW / 2.))
                    .map(|d| {
                        if side == "left" {
                            d.left_2()
                        } else {
                            d.right_2()
                        }
                    })
                    .size(px(HEADER_ARROW))
                    .rounded_full()
                    .bg(palette::alpha(base, 0xA6))
                    .flex()
                    .items_center()
                    .justify_center()
                    .cursor_pointer()
                    .opacity(0.)
                    .group_hover("biography-header", |d| d.opacity(1.))
                    .hover(|d| d.bg(palette::alpha(base, 0xE6)))
                    .on_mouse_down(
                        MouseButton::Left,
                        cx.listener(move |this, _: &MouseDownEvent, _, cx| {
                            cx.stop_propagation();
                            this.step(delta, cx);
                        }),
                    )
                    .child(
                        svg()
                            .path(icon)
                            .size(px(14.))
                            .text_color(palette::text_bright()),
                    )
            };
            band = band
                .group("biography-header")
                .child(arrow("left", icons::CHEVRON_LEFT, -1))
                .child(arrow("right", icons::CHEVRON_RIGHT, 1));
        }
        if self.config.header_overlay {
            let base = palette::bg_root();
            band = band.child(
                div()
                    .absolute()
                    .left_0()
                    .right_0()
                    .bottom_0()
                    .pt(px(OVERLAY_SCRIM_H))
                    .bg(linear_gradient(
                        0.0,
                        linear_color_stop(scrim(base, 0xD9), 0.0),
                        linear_color_stop(scrim(base, 0x00), 1.0),
                    ))
                    .child(
                        self.title_block(artist)
                            .px(tokens::SPACE_MD)
                            .pb(tokens::SPACE_SM),
                    ),
            );
        }
        Some(band)
    }

    fn title_block(&self, artist: &Artist) -> Div {
        let profile = &artist.profile;
        let mut name = div()
            .flex()
            .flex_row()
            .items_center()
            .gap(tokens::SPACE_SM)
            .min_w_0();

        if self.config.profile && !profile.country.is_empty() {
            let glyph = self.config.flag.then(|| flag(&profile.country)).flatten();
            name = name.child(match glyph {
                Some(flag) => div().text_lg().child(flag),
                None => chip(profile.country.clone()),
            });
        }
        name = name.child(
            div()
                .text_lg()
                .text_color(palette::text_bright())
                .child(SharedString::from(artist.info.name.clone())),
        );
        let mut block = div().flex().flex_col().gap(px(2.)).min_w_0().child(name);
        if self.config.profile
            && let Some(years) = years_active(profile)
        {
            block = block.child(
                div()
                    .text_xs()
                    .text_color(palette::text_muted())
                    .child(years),
            );
        }
        block
    }

    fn sheet(
        &mut self,
        artist: &Artist,
        key: &str,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Div {
        let info = &artist.info;
        let fill = self.config.bio_fill;
        // While filling, stretch to the panel's height so the box has spare room to take.
        let mut column = div()
            .flex()
            .flex_col()
            .w_full()
            .when(fill, |d| d.flex_grow().flex_shrink_0());
        let header = self.header(artist, window, cx);
        let overlaid = header.is_some() && self.config.header_overlay;
        if let Some(header) = header {
            column = column.child(header);
        }
        let mut content = div()
            .flex()
            .flex_col()
            .w_full()
            .when(fill, |d| d.flex_grow())
            .p(tokens::SPACE_MD)
            .gap(tokens::SPACE_SM);
        if !overlaid {
            content = content.child(self.title_block(artist));
        }
        if self.config.stats && (info.listeners > 0 || info.playcount > 0) {
            content = content.child(
                div()
                    .flex()
                    .flex_row()
                    .gap(tokens::SPACE_MD)
                    .text_xs()
                    .text_color(palette::text_muted())
                    .child(rox_i18n::t!(
                        "biography-listeners-count",
                        count = fmt_count(info.listeners)
                    ))
                    .child(rox_i18n::t!(
                        "biography-plays-count",
                        count = fmt_count(info.playcount)
                    )),
            );
        }
        if self.config.tags && !info.tags.is_empty() {
            content = content.child(
                div()
                    .flex()
                    .flex_row()
                    .flex_wrap()
                    .gap(tokens::SPACE_XS)
                    .children(
                        info.tags
                            .iter()
                            .enumerate()
                            .map(|(i, tag)| tag_chip(i, tag.clone(), self.state.clone())),
                    ),
            );
        }
        if info.bio.is_empty() {
            content = content.child(
                div()
                    .text_color(palette::text_faint())
                    .child(rox_i18n::t!("biography-no-text")),
            );
        } else {
            // Escaped so the article can't format itself.
            let markdown = bio_markdown(
                &info.bio,
                info.links.as_deref().unwrap_or(&[]),
                bio_link_opens,
            );
            let text = TextView::markdown(
                SharedString::from(format!("biography-bio-{key}")),
                markdown,
                window,
                cx,
            )
            .selectable(true)
            .style(TextViewStyle::default().paragraph_gap(gpui::rems(0.5)));
            let over_image = self.config.background && artist.background.is_some();
            content = self.bio(content, key, text, over_image, cx);
        }
        if let Some(list) = self.top_tracks(artist, key, window, cx) {
            content = content.child(list);
        }
        if self.config.similar && !info.similar.is_empty() {
            let held = self.held(cx);
            let query = self.state.query.clone();
            let chips: Vec<Stateful<Div>> = info
                .similar
                .iter()
                .enumerate()
                .map(|(i, name)| {
                    let library = held.get(&fold_name(name)).cloned();
                    self.similar_chip(i, name.clone(), library, query.clone(), cx)
                })
                .collect();
            content = content.child(
                div()
                    .mt(tokens::SPACE_XS)
                    .flex()
                    .flex_col()
                    .gap(px(2.))
                    .child(heading(rox_i18n::t!("biography-similar-heading")))
                    .child(
                        div()
                            .mt(px(2.))
                            .flex()
                            .flex_row()
                            .flex_wrap()
                            .gap(tokens::SPACE_XS)
                            .children(chips),
                    ),
            );
        }

        if !info.url.is_empty() {
            let url = info.url.clone();
            let byline = match &artist.from_plugin {
                Some(plugin) => rox_i18n::t!("biography-from-plugin", plugin = plugin.as_str()),
                None => rox_i18n::t!("biography-from-lastfm"),
            };
            // The provider names the link, so only a plain https one opens.
            let opens = rox_core::desktop::plain_https(&url);
            content = content.child(
                div().mt(tokens::SPACE_XS).text_xs().child(
                    div()
                        .text_color(palette::text_faint())
                        .when(opens, |d| {
                            d.hover(|d| d.text_color(palette::text_muted()))
                                .cursor_pointer()
                                .on_mouse_down(MouseButton::Left, move |_, _, cx| {
                                    rox_core::desktop::open_url(
                                        cx,
                                        "biography: open source link",
                                        &url,
                                    )
                                })
                        })
                        .child(byline),
                ),
            );
        }
        let scroll = div()
            .id("biography-sheet")
            .size_full()
            .overflow_y_scroll()
            .track_scroll(&self.scroll)
            .when(fill, |d| d.flex().flex_col())
            .child(column.child(content));

        let mut root = div().flex_1().min_h_0().w_full().relative();
        if self.config.background
            && let Some(image) = &artist.background
        {
            let base = palette::bg_root();
            let opacity = (self.config.background_opacity / 100.).clamp(0., 1.);
            root = root
                .child(
                    div().absolute().inset_0().opacity(opacity).child(
                        img(image.clone())
                            .overflow_hidden()
                            .object_fit(ObjectFit::Cover)
                            .size_full(),
                    ),
                )
                .child(div().absolute().inset_0().bg(linear_gradient(
                    0.0,
                    linear_color_stop(base, 0.0),
                    linear_color_stop(scrim(base, 0xA6), 1.0),
                )));
        }
        // gpui's overflow scroll draws no bar of its own.
        root.child(scroll).child(
            div()
                .absolute()
                .inset_0()
                .child(Scrollbar::vertical(&self.scroll)),
        )
    }

    fn slide(&mut self, i: usize, open: bool, cx: &mut Context<Self>) {
        let from = self.slides.get(&i).map_or(0., Slide::shown);
        let at = Instant::now();
        self.slides.insert(i, Slide { from, open, at });
        cx.notify();
    }

    fn top_tracks(
        &mut self,
        artist: &Artist,
        key: &str,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Option<Div> {
        if !self.config.top_tracks {
            return None;
        }
        let tracks = artist.info.top_tracks.as_deref().unwrap_or(&[]);
        if tracks.is_empty() {
            return None;
        }
        if self.slides.values().any(Slide::moving) {
            window.request_animation_frame();
        }
        let matches = self.matches_for(key, &artist.info.name, tracks, cx);
        let shown = tracks.len().min(self.config.top_tracks_count.max(1));
        let mut list = div()
            .mt(tokens::SPACE_XS)
            .flex()
            .flex_col()
            .gap(px(2.))
            .child(heading(rox_i18n::t!("biography-top-tracks-heading")));
        for (i, track) in tracks.iter().take(shown).enumerate() {
            let held = match matches.get(i).copied().flatten() {
                Some(id) => Ok(id),
                None => Err(Unheld {
                    key: key.to_string(),
                    artist: artist.info.name.clone(),
                    title: track.name.clone(),
                }),
            };
            list = list.child(self.top_track_row(i, track, held, cx));
        }
        Some(list)
    }

    fn top_track_row(
        &self,
        i: usize,
        track: &TopTrack,
        held: Result<i64, Unheld>,
        cx: &mut Context<Self>,
    ) -> Stateful<Div> {
        let glyph = |path: &'static str| {
            svg()
                .path(path)
                .size(px(12.))
                .text_color(palette::accent())
                .cursor_pointer()
        };
        let mut actions = div()
            .flex_none()
            .w(px(TRACK_ACTIONS_W))
            .flex()
            .flex_row()
            .items_center()
            .gap(px(6.));
        // A lookup's spinner or warning stays out without the pointer.
        let mut held_open = false;
        let mut row = div()
            .id(("biography-top-track", i))
            .on_hover(cx.listener(move |this, hovered: &bool, _, cx| {
                this.slide(i, *hovered, cx);
            }))
            .w_full()
            .flex()
            .flex_row()
            .items_center()
            .gap(tokens::SPACE_SM)
            .px(tokens::SPACE_XS)
            .py(px(2.))
            .rounded(tokens::RADIUS);
        let selected = held
            .as_ref()
            .is_ok_and(|&id| self.state.selection.read(cx).tracks() == [id]);
        let title_color = match held {
            Ok(_) => palette::text(),
            Err(_) => palette::text_faint(),
        };

        if let Ok(id) = held {
            actions = actions
                .child(glyph(icons::PLAY).on_mouse_down(
                    MouseButton::Left,
                    cx.listener(move |this, _: &MouseDownEvent, _, cx| {
                        cx.stop_propagation();
                        this.play(id, false, cx);
                    }),
                ))
                .child(glyph(icons::PLUS).on_mouse_down(
                    MouseButton::Left,
                    cx.listener(move |this, _: &MouseDownEvent, _, cx| {
                        cx.stop_propagation();
                        this.play(id, true, cx);
                    }),
                ));
            row = row
                .cursor_pointer()
                .when(selected, |d| d.bg(palette::alpha(palette::accent(), 0x26)))
                .when(!selected, |d| {
                    d.hover(|d| d.bg(palette::bg_control_hover()))
                })
                .on_mouse_down(
                    MouseButton::Left,
                    cx.listener(move |this, event: &MouseDownEvent, _, cx| {
                        if event.click_count > 1 {
                            this.play(id, false, cx);
                        } else {
                            this.select(id, cx);
                        }
                    }),
                )
                .on_mouse_down(
                    MouseButton::Right,
                    cx.listener(move |this, _: &MouseDownEvent, _, cx| {
                        this.menu_row = Some(Ok(id));
                        this.select(id, cx);
                    }),
                );
        } else if let Err(wanted) = held {
            let (play, queue, open) = (wanted.clone(), wanted.clone(), wanted.clone());
            let finding = self
                .finding
                .as_ref()
                .filter(|(key, title, _)| *key == wanted.key && *title == wanted.title)
                .map(|(_, _, finding)| finding.clone());
            let retry = cx.listener(move |this, _: &MouseDownEvent, window, cx| {
                cx.stop_propagation();
                this.play_unheld(play.clone(), None, false, Some(window), cx);
            });

            held_open = finding.is_some();
            let slot = match finding {
                None => glyph(icons::PLAY)
                    .on_mouse_down(MouseButton::Left, retry)
                    .into_any_element(),

                Some(Finding::Searching) => div()
                    .flex()
                    .child(Spinner::new().xsmall().color(palette::accent().into()))
                    .into_any_element(),

                Some(Finding::Missed(message)) => div()
                    .id(("biography-top-track-missed", i))
                    .flex()
                    .cursor_pointer()
                    .child(
                        svg()
                            .path(icons::ALERT)
                            .size(px(12.))
                            .text_color(palette::tone_warn()),
                    )
                    .tooltip(move |window, cx| Tooltip::new(message.clone()).build(window, cx))
                    .on_mouse_down(MouseButton::Left, retry)
                    .into_any_element(),
            };

            actions = actions.child(slot).child(glyph(icons::PLUS).on_mouse_down(
                MouseButton::Left,
                cx.listener(move |this, _: &MouseDownEvent, window, cx| {
                    cx.stop_propagation();
                    this.play_unheld(queue.clone(), None, true, Some(window), cx);
                }),
            ));
            row = row
                .cursor_pointer()
                .hover(|d| d.bg(palette::bg_control_hover()))
                .tooltip(|window, cx| {
                    Tooltip::new(rox_i18n::t!("history-unknown-row")).build(window, cx)
                })
                .on_mouse_down(
                    MouseButton::Left,
                    cx.listener(move |this, event: &MouseDownEvent, window, cx| {
                        if event.click_count > 1 {
                            this.play_unheld(open.clone(), None, false, Some(window), cx);
                        }
                    }),
                )
                .on_mouse_down(
                    MouseButton::Right,
                    cx.listener(move |this, _: &MouseDownEvent, _, _| {
                        this.menu_row = Some(Err(wanted.clone()));
                    }),
                );
        }

        let shown = if held_open {
            1.
        } else {
            self.slides.get(&i).map_or(0., Slide::shown)
        };
        // The buttons' room opens between the number and the title, pushing the title along.
        let slot = div()
            .flex_none()
            .w((px(TRACK_ACTIONS_W) + tokens::SPACE_SM) * shown)
            .overflow_hidden()
            .opacity(shown)
            .child(actions);

        row.child(
            div()
                .flex_none()
                .w(px(18.))
                .text_xs()
                .text_color(palette::text_muted())
                .child(SharedString::from(format!("{}.", i + 1))),
        )
        .child(
            div()
                .flex_1()
                .min_w_0()
                .flex()
                .flex_row()
                .items_center()
                .child(slot)
                .child(
                    div()
                        .flex_1()
                        .min_w_0()
                        .truncate()
                        .text_color(title_color)
                        .child(SharedString::from(track.name.clone())),
                ),
        )
        .when(track.listeners > 0, |d| {
            d.child(
                div()
                    .flex_none()
                    .text_xs()
                    .text_color(palette::text_faint())
                    .child(SharedString::from(fmt_count(track.listeners))),
            )
        })
    }

    fn similar_chip(
        &self,
        i: usize,
        name: String,
        library: Option<(FilterField, String)>,
        query: Entity<SharedQuery>,
        cx: &mut Context<Self>,
    ) -> Stateful<Div> {
        let held = library.is_some();
        let browse = name.clone();
        let mut chip = chip(name)
            .id(("biography-similar", i))
            .flex()
            .flex_row()
            .items_center()
            .gap(px(4.))
            .cursor_pointer()
            .when(!held, |d| d.text_color(palette::text_faint()))
            .hover(|d| d.bg(palette::bg_control_hover()))
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(move |this, _: &MouseDownEvent, _, cx| {
                    this.browse(browse.clone(), cx);
                }),
            );

        if let Some((field, value)) = library {
            chip = chip.child(
                svg()
                    .path(icons::SEARCH)
                    .size(px(11.))
                    .flex_none()
                    .text_color(palette::accent())
                    .on_mouse_down(MouseButton::Left, move |_, window, cx| {
                        cx.stop_propagation();
                        shared_query::find_pick(&query, field, &value, window, cx);
                    }),
            );
        }
        chip
    }
}

/// A box that takes the column's spare height, from `floor` up to the text's height. Position
/// its content absolutely so it doesn't set the size.
fn fill_box(floor: Pixels, text: Option<Pixels>) -> Div {
    let floor = text.map_or(floor, |text| floor.min(text));
    let mut holder = div().relative().flex_grow().flex_basis(px(0.)).min_h(floor);
    if let Some(text) = text {
        holder = holder.max_h(text);
    }
    holder
}

/// Whether the box should consume a wheel step. gpui has already added the step to `offset` and
/// only clamps it at the next paint.
fn keeps_wheel(offset: Pixels, delta: Pixels, max: Pixels) -> bool {
    let before = (offset - delta).clamp(-max, px(0.));
    max > px(0.) && ((delta > px(0.) && before < px(0.)) || (delta < px(0.) && before > -max))
}

/// Whether the box is scrolled to its end. Text that doesn't scroll has no end to reach.
fn at_end(offset: Pixels, max: Pixels) -> bool {
    max > px(0.) && -offset >= max - px(0.5)
}

/// Whether the sheet shows everything in it without scrolling.
fn sheet_fits(sheet: &ScrollHandle) -> bool {
    sheet.max_offset().height <= px(0.5)
}

/// The text view opens links straight through the platform, past `rox_core::desktop`,
/// so a link it shouldn't open must never be written as one.
fn bio_link_opens(url: &str) -> bool {
    if rox_core::desktop::native_dialogs_refused() {
        static SAID: std::sync::Once = std::sync::Once::new();
        SAID.call_once(|| log::warn!("native link refused: biography: its links draw as text"));

        return false;
    }

    rox_core::desktop::plain_https(url)
}

fn bio_markdown(bio: &str, links: &[BioLink], opens: impl Fn(&str) -> bool) -> String {
    fn escape(text: &str, out: &mut String) {
        for ch in text.chars() {
            if matches!(
                ch,
                '\\' | '`'
                    | '*'
                    | '_'
                    | '{'
                    | '}'
                    | '['
                    | ']'
                    | '('
                    | ')'
                    | '#'
                    | '+'
                    | '-'
                    | '!'
                    | '<'
                    | '>'
                    | '|'
                    | '~'
            ) || autolinks(ch, out)
            {
                out.push('\\');
            }
            out.push(ch);
        }
    }

    // GFM autolinks bare `https://..`, `www.` and `name@host` text past the link check.
    // An escaped colon, at or `www` dot reads the same and links nothing.
    fn autolinks(ch: char, out: &str) -> bool {
        let www = || {
            out.len() >= 3
                && out.is_char_boundary(out.len() - 3)
                && out[out.len() - 3..].eq_ignore_ascii_case("www")
        };

        matches!(ch, ':' | '@') || (ch == '.' && www())
    }
    let mut out = String::with_capacity(bio.len() + links.len() * 64);
    let mut at = 0;
    let mut sorted: Vec<&BioLink> = links
        .iter()
        .filter(|link| link.start < link.end && link.end <= bio.len())
        .filter(|link| bio.is_char_boundary(link.start) && bio.is_char_boundary(link.end))
        .collect();
    sorted.sort_by_key(|link| link.start);
    for link in sorted {
        if link.start < at {
            continue;
        }

        let url = link
            .url
            .replace(' ', "%20")
            .replace('(', "%28")
            .replace(')', "%29");
        if !opens(&url) {
            continue;
        }

        escape(&bio[at..link.start], &mut out);
        out.push('[');
        escape(&bio[link.start..link.end], &mut out);
        out.push_str("](");
        out.push_str(&url);
        out.push(')');
        at = link.end;
    }
    escape(&bio[at..], &mut out);
    out
}

fn fold_name(name: &str) -> String {
    providers::normalize(&rox_library::fold::fold(name))
}

fn held_index(tables: [(FilterField, &[String]); 2]) -> HashMap<String, (FilterField, String)> {
    let mut index = HashMap::new();
    for (field, strings) in tables {
        let names = strings.iter();
        for name in names.filter(|name| !name.is_empty() && !name.contains(';')) {
            index
                .entry(fold_name(name))
                .or_insert_with(|| (field, name.clone()));
        }
    }
    index
}

fn credits(tag: &str, is_known: &dyn Fn(&str) -> bool) -> Vec<String> {
    let mut out = Vec::new();
    for segment in tag.split([';', '/']) {
        for run in split_features(segment) {
            let parts: Vec<&str> = run
                .split(',')
                .map(str::trim)
                .filter(|part| !part.is_empty())
                .collect();
            let glues =
                |run: &[&str]| is_known(&run.join(", ")) && !run.iter().all(|part| is_known(part));

            let mut i = 0;
            while i < parts.len() {
                let mut end = i + 1;
                for j in (i + 2..=parts.len()).rev() {
                    if glues(&parts[i..j]) {
                        end = j;
                        break;
                    }
                }
                let name = parts[i..end].join(", ");
                let glued = end - i > 1;
                i = end;

                let sides: Vec<String> = if glued {
                    Vec::new()
                } else {
                    name.split(" & ")
                        .map(str::trim)
                        .filter(|side| !side.is_empty())
                        .map(String::from)
                        .collect()
                };

                out.push(name);
                if sides.len() > 1 {
                    out.extend(sides);
                }
            }
        }
    }
    out
}

fn split_features(segment: &str) -> Vec<&str> {
    let mut out = Vec::new();
    let mut rest = segment;
    loop {
        let lower = rest.to_lowercase();
        let cut = [" feat. ", " ft. ", " featuring ", " feat ", " ft "]
            .iter()
            .filter_map(|join| lower.find(join).map(|at| (at, join.len())))
            .min_by_key(|(at, _)| *at);
        match cut {
            Some((at, len)) => {
                let head = rest[..at].trim();
                if !head.is_empty() {
                    out.push(head);
                }
                rest = &rest[at + len..];
            }
            None => {
                let tail = rest.trim();
                if !tail.is_empty() {
                    out.push(tail);
                }
                return out;
            }
        }
    }
}

fn flag(code: &str) -> Option<SharedString> {
    let code = code.trim();
    if code.len() != 2 || !code.bytes().all(|b| b.is_ascii_alphabetic()) {
        return None;
    }
    let flag: String = code
        .bytes()
        .map(|b| char::from_u32(0x1F1E6 + u32::from(b.to_ascii_uppercase() - b'A')))
        .collect::<Option<String>>()?;
    Some(flag.into())
}

fn scrim(base: Rgba, a: u8) -> Rgba {
    palette::alpha(base, (f32::from(a) * base.a).round() as u8)
}

fn heading(text: SharedString) -> Div {
    div()
        .text_xs()
        .text_color(palette::text_muted())
        .child(text)
}

fn years_active(profile: &ArtistProfile) -> Option<SharedString> {
    let from = profile.formed?;
    match profile.ended {
        Some(to) => Some(rox_i18n::t!(
            "biography-active-between",
            from = from.to_string(),
            to = to.to_string()
        )),
        None if profile.disbanded => None,
        None => Some(rox_i18n::t!(
            "biography-active-since",
            from = from.to_string()
        )),
    }
}

fn quiet(text: impl Into<SharedString>) -> Div {
    div()
        .size_full()
        .flex()
        .items_center()
        .justify_center()
        .p(tokens::SPACE_MD)
        .child(
            div()
                .min_w_0()
                .text_center()
                .text_color(palette::text_faint())
                .child(text.into()),
        )
}

fn loading(text: impl Into<SharedString>) -> Div {
    div()
        .size_full()
        .flex()
        .flex_col()
        .items_center()
        .justify_center()
        .gap(tokens::SPACE_SM)
        .p(tokens::SPACE_MD)
        .text_color(palette::text_faint())
        .child(Spinner::new().with_size(Size::Small))
        .child(div().child(text.into()))
}

fn tag_chip(i: usize, tag: String, state: AppState) -> gpui::AnyElement {
    let value = tag.clone();
    chip(tag)
        .id(("biography-tag", i))
        .cursor_pointer()
        .hover(|d| d.text_color(palette::accent()))
        .on_click(move |_, window, cx| {
            rox_panel_api::openers::show_genre(state.clone(), value.clone(), window, cx)
        })
        .into_any_element()
}

fn chip(tag: String) -> Div {
    div()
        .px(tokens::SPACE_SM)
        .py(px(2.))
        .rounded_full()
        .bg(palette::bg_control())
        .text_xs()
        .text_color(palette::text_secondary())
        .child(SharedString::from(tag))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn credits_split_lists_and_features() {
        let none = |_: &str| false;
        assert_eq!(
            credits("BABYMETAL, Electric Callboy", &none),
            ["BABYMETAL", "Electric Callboy"]
        );
        assert_eq!(
            credits("Poppy feat. BABYMETAL", &none),
            ["Poppy", "BABYMETAL"]
        );
        assert_eq!(credits("A ft. B / C; D", &none), ["A", "B", "C", "D"]);
        assert_eq!(credits("  ", &none), Vec::<String>::new());
    }

    #[test]
    fn a_known_comma_name_glues_unless_its_parts_are_acts_too() {
        let known = |name: &str| {
            [
                "Earth, Wind & Fire",
                "Bring Me The Horizon, BABYMETAL",
                "Bring Me the Horizon",
                "BABYMETAL",
            ]
            .iter()
            .any(|act| fold_name(act) == fold_name(name))
        };

        assert_eq!(
            credits("Earth, Wind & Fire", &known),
            ["Earth, Wind & Fire"]
        );

        assert_eq!(
            credits("Bring Me The Horizon, BABYMETAL", &known),
            ["Bring Me The Horizon", "BABYMETAL"]
        );

        assert_eq!(
            credits("Bring Me The Horizon, BABYMETAL", &|name: &str| {
                fold_name(name) == fold_name("Bring Me The Horizon, BABYMETAL")
                    || fold_name(name) == fold_name("BABYMETAL")
            }),
            ["Bring Me The Horizon, BABYMETAL"]
        );
    }

    #[test]
    fn an_ampersand_reads_whole_first_and_then_each_side() {
        let none = |_: &str| false;
        assert_eq!(
            credits("Teddy Killerz & Billain", &none),
            ["Teddy Killerz & Billain", "Teddy Killerz", "Billain"]
        );
        assert_eq!(
            credits("Teddy Killerz & Billain, Foo", &none),
            ["Teddy Killerz & Billain", "Teddy Killerz", "Billain", "Foo"]
        );

        let duo = |name: &str| fold_name(name) == fold_name("Simon & Garfunkel");
        assert_eq!(
            credits("Simon & Garfunkel", &duo),
            ["Simon & Garfunkel", "Simon", "Garfunkel"]
        );
        assert_eq!(credits("Simon & ", &none), ["Simon &"]);
    }

    #[test]
    fn a_link_that_doesnt_open_is_written_as_its_text() {
        let bio = "Wiki, File";
        let links = vec![
            BioLink {
                start: 0,
                end: 4,
                url: "https://x/w".into(),
            },
            BioLink {
                start: 6,
                end: 10,
                url: "file:///etc/hostname".into(),
            },
        ];

        assert_eq!(
            bio_markdown(bio, &links, rox_core::desktop::plain_https),
            "[Wiki](https://x/w), File"
        );
        assert_eq!(bio_markdown(bio, &links, |_| false), "Wiki, File");
    }

    #[test]
    fn bio_markdown_escapes_text_and_writes_links() {
        let bio = "Formed with Other in 1993. *Not* a list:\n\n1. one";
        let links = vec![BioLink {
            start: 12,
            end: 17,
            url: "https://x/Other (band)".into(),
        }];
        assert_eq!(
            bio_markdown(bio, &links, |_| true),
            "Formed with [Other](https://x/Other%20%28band%29) in 1993. \\*Not\\* a list\\:\n\n1. one"
        );
        assert_eq!(bio_markdown("a [b]", &[], |_| true), "a \\[b\\]");
        assert_eq!(
            bio_markdown("see https://x.y, www.x.y or me@x.y", &[], |_| true),
            "see https\\://x.y, www\\.x.y or me\\@x.y"
        );
    }

    #[test]
    fn held_names_fold_and_keep_the_library_spelling() {
        let artists = ["Madeon".to_string(), "Mat Zo & Porter Robinson".to_string()];
        let album_artists = ["MADEON".to_string(), String::new(), "Doss".to_string()];
        let held = held_index([
            (FilterField::Artist, &artists[..]),
            (FilterField::AlbumArtist, &album_artists[..]),
        ]);
        assert_eq!(
            held.get(&fold_name("madeon")),
            Some(&(FilterField::Artist, "Madeon".to_string()))
        );
        assert_eq!(
            held.get(&fold_name("Mat Zo and Porter Robinson")),
            None,
            "an ampersand and an 'and' are different names"
        );
        assert_eq!(
            held.get(&fold_name("doss")),
            Some(&(FilterField::AlbumArtist, "Doss".to_string()))
        );
        assert!(
            !held.contains_key(""),
            "an empty symbol never counts as held"
        );
        assert_eq!(held.len(), 3);
    }

    #[test]
    fn a_known_act_keeps_its_comma() {
        let known = |name: &str| fold_name(name) == fold_name("Earth, Wind & Fire");
        assert_eq!(
            credits("Earth, Wind & Fire", &known),
            ["Earth, Wind & Fire"]
        );
        assert_eq!(
            credits("Earth, Wind & Fire, Emotions", &known),
            ["Earth, Wind & Fire", "Emotions"]
        );
        assert_eq!(
            credits("Emotions feat. Earth, Wind & Fire", &known),
            ["Emotions", "Earth, Wind & Fire"]
        );
        assert_eq!(
            credits("BABYMETAL, Electric Callboy", &known),
            ["BABYMETAL", "Electric Callboy"]
        );
    }

    #[test]
    fn country_codes_become_flags() {
        assert_eq!(
            flag("JP").map(|f| f.to_string()).as_deref(),
            Some("\u{1F1EF}\u{1F1F5}")
        );
        assert_eq!(
            flag("gb").map(|f| f.to_string()).as_deref(),
            Some("\u{1F1EC}\u{1F1E7}")
        );
        assert!(flag("").is_none());
        assert!(flag("XWX").is_none());
    }

    #[test]
    fn years_line_follows_the_record() {
        let mut profile = ArtistProfile::default();
        assert!(years_active(&profile).is_none());
        profile.formed = Some(2013);
        assert!(years_active(&profile).is_some());
        profile.disbanded = true;
        assert!(years_active(&profile).is_none());
        profile.ended = Some(2020);
        assert!(years_active(&profile).is_some());
    }

    #[test]
    fn the_wheel_leaves_the_biography_box_at_its_ends() {
        let max = px(100.);
        // In the middle both directions scroll the box.
        assert!(keeps_wheel(px(-30.), px(20.), max));
        assert!(keeps_wheel(px(-70.), px(-20.), max));
        // At the top or the bottom the step past it goes to the panel.
        assert!(!keeps_wheel(px(20.), px(20.), max));
        assert!(!keeps_wheel(px(-120.), px(-20.), max));
        // Text that fits never holds the wheel.
        assert!(!keeps_wheel(px(-20.), px(-20.), px(0.)));
    }

    #[test]
    fn the_biography_box_knows_its_end() {
        let max = px(100.);
        assert!(!at_end(px(0.), max));
        assert!(!at_end(px(-50.), max));
        assert!(at_end(px(-100.), max));
        // A fraction short, or a step gpui hasn't clamped yet, is still the end.
        assert!(at_end(px(-99.6), max));
        assert!(at_end(px(-120.), max));
        // Text that doesn't scroll keeps its button.
        assert!(!at_end(px(0.), px(0.)));
    }

    /// Mimics the sheet's layout: a filling box, or an expanded one, followed by one row.
    struct Sheet {
        above: f32,
        text: f32,
        expanded: bool,
        sheet: ScrollHandle,
        holder: ScrollHandle,
        below: ScrollHandle,
    }

    impl Render for Sheet {
        fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
            div().w(px(400.)).h(px(600.)).child(
                div()
                    .id("sheet")
                    .size_full()
                    .overflow_y_scroll()
                    .track_scroll(&self.sheet)
                    .flex()
                    .flex_col()
                    .child(
                        div()
                            .flex()
                            .flex_col()
                            .w_full()
                            .flex_grow()
                            .flex_shrink_0()
                            .child(
                                div()
                                    .flex()
                                    .flex_col()
                                    .w_full()
                                    .flex_grow()
                                    .child(div().h(px(self.above)))
                                    .when(self.expanded, |d| d.child(div().h(px(self.text))))
                                    .when(!self.expanded, |d| {
                                        d.child(
                                            fill_box(px(100.), Some(px(self.text))).child(
                                                div()
                                                    .id("box")
                                                    .absolute()
                                                    .inset_0()
                                                    .overflow_y_scroll()
                                                    .track_scroll(&self.holder)
                                                    .child(div().h(px(self.text))),
                                            ),
                                        )
                                    })
                                    .child(
                                        div()
                                            .id("below")
                                            .h(px(50.))
                                            .overflow_y_scroll()
                                            .track_scroll(&self.below),
                                    ),
                            ),
                    ),
            )
        }
    }

    /// Returns the box height and the next row's top, in a 600px panel.
    fn filled(cx: &mut gpui::TestAppContext, above: f32, text: f32) -> (Pixels, Pixels) {
        let holder = ScrollHandle::default();
        let below = ScrollHandle::default();
        let (_, cx) = cx.add_window_view(|_, _| Sheet {
            above,
            text,
            expanded: false,
            sheet: ScrollHandle::default(),
            holder: holder.clone(),
            below: below.clone(),
        });
        cx.run_until_parked();
        (holder.bounds().size.height, below.bounds().top())
    }

    #[gpui::test]
    fn a_filling_box_takes_the_leftover_room(cx: &mut gpui::TestAppContext) {
        // Long text fills the spare height, and the next row ends at the panel's bottom.
        assert_eq!(filled(cx, 200., 2000.), (px(350.), px(550.)));
        // With no spare room, the box stays at its minimum and the sheet scrolls.
        assert_eq!(filled(cx, 580., 2000.), (px(100.), px(680.)));
        // Short text leaves no gap, even when shorter than the minimum height.
        assert_eq!(filled(cx, 200., 120.), (px(120.), px(320.)));
        assert_eq!(filled(cx, 200., 40.), (px(40.), px(240.)));
    }

    /// Whether a 600px panel shows an expanded sheet whole.
    fn expanded_fits(cx: &mut gpui::TestAppContext, above: f32, text: f32) -> bool {
        let sheet = ScrollHandle::default();
        let (_, cx) = cx.add_window_view(|_, _| Sheet {
            above,
            text,
            expanded: true,
            sheet: sheet.clone(),
            holder: ScrollHandle::default(),
            below: ScrollHandle::default(),
        });
        cx.run_until_parked();
        sheet_fits(&sheet)
    }

    #[gpui::test]
    fn an_expanded_box_is_only_collapsible_while_the_sheet_scrolls(cx: &mut gpui::TestAppContext) {
        // The rows come to 200 + 300 + 50, inside the panel.
        assert!(expanded_fits(cx, 200., 300.));
        assert!(expanded_fits(cx, 200., 350.));
        assert!(!expanded_fits(cx, 200., 351.));
        assert!(!expanded_fits(cx, 200., 2000.));
    }

    #[test]
    fn the_biography_limit_is_written_only_once_changed() {
        let written = serde_json::to_value(BiographyConfig::default()).unwrap();
        assert!(written.get("limit_bio").is_none());
        assert!(written.get("bio_height").is_none());
        assert!(written.get("bio_fill").is_none());
        let loaded: BiographyConfig = serde_json::from_str("{}").unwrap();
        assert!(!loaded.limit_bio);
        assert_eq!(loaded.bio_height, BIO_H_DEFAULT);
    }

    #[test]
    fn builtin_presets_round_trip_through_the_dump() {
        let presets = builtin_presets();
        let keys: HashSet<_> = presets.iter().map(|(key, _)| *key).collect();
        assert_eq!(keys.len(), presets.len());

        for (key, config) in presets {
            let info = rox_dock::PanelInfo::panel(serde_json::to_value(&config).unwrap());
            let back: BiographyConfig = panel::config_from_info(&info);

            assert_eq!(back.portrait, config.portrait, "{key}");
            assert_eq!(back.header_aspect, config.header_aspect, "{key}");
            assert_eq!(back.header_blur, config.header_blur, "{key}");
            assert_eq!(back.header_height, config.header_height, "{key}");
            assert_eq!(back.header_fanart, config.header_fanart, "{key}");
            assert_eq!(back.cycle, config.cycle, "{key}");
            assert_eq!(back.cycle_secs, config.cycle_secs, "{key}");
            assert_eq!(back.background, config.background, "{key}");
            assert_eq!(back.background_opacity, config.background_opacity, "{key}");
            assert_eq!(back.profile, config.profile, "{key}");
            assert_eq!(back.flag, config.flag, "{key}");
            assert_eq!(back.stats, config.stats, "{key}");
            assert_eq!(back.tags, config.tags, "{key}");
            assert_eq!(back.top_tracks, config.top_tracks, "{key}");
            assert_eq!(back.top_tracks_count, config.top_tracks_count, "{key}");
            assert_eq!(back.similar, config.similar, "{key}");
            assert_eq!(back.hide_empty, config.hide_empty, "{key}");
            assert!(back.chrome.title.is_none(), "{key}");
        }
    }

    #[test]
    fn a_saved_config_without_hide_empty_loads_with_it_off() {
        let old = serde_json::json!({
            "title": "About the artist",
            "source": "playing",
            "portrait": true,
            "similar": false
        });
        let back: BiographyConfig = panel::config_from_info(&rox_dock::PanelInfo::panel(old));

        assert!(!back.hide_empty);
        assert!(!back.similar);
        assert_eq!(back.chrome.title.as_deref(), Some("About the artist"));
    }

    #[test]
    fn hide_empty_is_written_only_when_on() {
        let off = serde_json::to_value(BiographyConfig::default()).unwrap();
        assert!(off.get("hide_empty").is_none());

        let on = BiographyConfig {
            hide_empty: true,
            ..BiographyConfig::default()
        };
        let info = rox_dock::PanelInfo::panel(serde_json::to_value(&on).unwrap());
        let back: BiographyConfig = panel::config_from_info(&info);
        assert!(back.hide_empty);
    }
}
