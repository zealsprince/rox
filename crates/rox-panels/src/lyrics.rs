use std::ops::Range;
use std::sync::Arc;
use std::time::{Duration, Instant};

use gpui::{
    AnyElement, App, Axis, Bounds, Context, Div, EventEmitter, FocusHandle, Focusable, FontWeight,
    MouseButton, Pixels, Rgba, ScrollDelta, ScrollHandle, ScrollWheelEvent, SharedString, Size,
    Subscription, Task, WeakEntity, Window, canvas, div, prelude::*, px,
};
use gpui_component::menu::{PopupMenu, PopupMenuItem};
use gpui_component::{Icon, Side, Sizable};
use rox_dock::{Panel, PanelEvent, TabPanel};
use rox_library::cue::TrackKey;
use rox_library::lyrics::{
    self, Backing, Line, Lyrics, Singing, Subject, active_line, weave_rests,
};
use rox_panel_api::spin::Spinner;
use rox_services::lyrics::LyricsTarget;
use rox_services::player::song_clock;
use rox_viz::curve;
use serde::{Deserialize, Serialize};

use crate::assets::icons;
use crate::catalog::LibraryEvent;
use crate::design::{palette, tokens};
use crate::panel::{
    self, Align, AppState, PageBody, PanelChrome, PanelSettings, Query, ScrubState, Section,
    VAlign, align_rows, items, justify, justify_v, valign_rows,
};
use crate::panel_settings;
use crate::providers;
use crate::selection::SelectionEvent;
use crate::settings::lyrics_dir;
use crate::settings::ui as settings_ui;
use crate::source::{self, ResolvedTrack, TrackSource};

pub use rox_panel_api::actions::StampLine;

const FONT_MIN: f32 = 8.0;
const FONT_MAX: f32 = 34.0;

const FADE_SECS: f32 = 0.35;

/// The share of a one-line turn left when it lands: about the list's 1 px snap on a 40 px line.
const GLIDE_LANDED: f32 = 0.025;
const FADE_FLOOR: f32 = 0.15;

const WORD_RISE_SECS: f32 = 0.25;

/// How long an accented word takes to settle into the text color once it has risen.
const WORD_SETTLE_SECS: f32 = 0.7;

const WORD_RISE: f32 = 0.35;

const OVERSCAN: f32 = 0.5;

/// A wheel notch arrives as three lines.
const SCROLL_STEP_LINES: f32 = 3.0;

/// How long after the last scroll a browsed sheet goes back to the line being sung.
const BROWSE_HOLD: Duration = Duration::from_secs(5);

/// A seek reaches the clock a moment after the click. Following again before then would glide
/// back to the line the song is leaving.
const SEEK_SETTLE: Duration = Duration::from_millis(500);

/// How much faster One Line at a Time's old line fades out than the new one fades in. The two
/// cross in the same place, and at an even pace both are half there at once.
const LEAVING_RUSH: f32 = 2.5;

const GAP_MIN: f32 = 1.0;
const GAP_MAX: f32 = 20.0;

const EMPTY_INLINE_MAX_H: f32 = 120.0;

const SPACING_MIN: f32 = 1.2;
const SPACING_MAX: f32 = 3.0;

/// Furigana against the line's text size: the reading, and the row it sits in.
const RUBY_SIZE: f32 = 0.5;
const RUBY_ROW: f32 = 0.6;

/// A line with readings or a translation sets its text this tight, and the rest of its line
/// height pads the whole stack. The next line's readings then sit as far from it as plain
/// lines sit from each other, and never read as part of the translation above.
const STACK_LINE: f32 = 1.15;

const TRANSLATION_SIZE: f32 = 0.72;
const TRANSLATION_SPACING: f32 = 1.4;

/// Background vocals against the line they back.
const BACKING_SIZE: f32 = 0.75;
const BACKING_SPACING: f32 = 1.4;

/// How far a voice's colour pulls a line's text toward its hue.
const VOICE_TINT: f32 = 0.4;

fn line_height(font: f32, spacing: f32) -> f32 {
    font * spacing
}

#[derive(Clone, Copy, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum DimEdge {
    Top,
    Bottom,
    #[default]
    Both,
}

impl DimEdge {
    fn dims(self, above: bool) -> bool {
        match self {
            DimEdge::Top => above,
            DimEdge::Bottom => !above,
            DimEdge::Both => true,
        }
    }
}

#[derive(Clone, Copy, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum RestMark {
    #[default]
    Note,
    Dots,
    None,
}

impl RestMark {
    fn str(self) -> &'static str {
        match self {
            RestMark::Note => "\u{266a}",
            RestMark::Dots => "\u{2026}",
            RestMark::None => "",
        }
    }
}

#[derive(Clone, Copy, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum WordStyle {
    #[default]
    Fill,
    Build,
}

/// Which lines the read head runs through: none, those with a time for each word, or every one,
/// estimated where a line has no word times.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub enum FollowWords {
    Off,
    #[default]
    Synced,
    Always,
}

/// Off and Always are the plain switch a saved panel may hold.
#[derive(Serialize, Deserialize)]
#[serde(untagged)]
enum FollowWordsDump {
    Switch(bool),
    Named(String),
}

impl Serialize for FollowWords {
    fn serialize<S: serde::Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        match self {
            FollowWords::Off => FollowWordsDump::Switch(false),
            FollowWords::Synced => FollowWordsDump::Named("synced".into()),
            FollowWords::Always => FollowWordsDump::Switch(true),
        }
        .serialize(serializer)
    }
}

impl<'de> Deserialize<'de> for FollowWords {
    fn deserialize<D: serde::Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        Ok(match FollowWordsDump::deserialize(deserializer)? {
            FollowWordsDump::Switch(false) => FollowWords::Off,
            FollowWordsDump::Switch(true) => FollowWords::Always,
            FollowWordsDump::Named(_) => FollowWords::Synced,
        })
    }
}

impl FollowWords {
    fn follows(self, line: &lyrics::Line) -> bool {
        match self {
            FollowWords::Off => false,
            FollowWords::Synced => !line.words.is_empty(),
            FollowWords::Always => true,
        }
    }
}

/// What the wheel does over a synced sheet that follows playback.
#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum WheelAction {
    #[default]
    Browse,
    Seek,
}

impl WheelAction {
    /// A saved panel without the key seeks, while a new panel browses.
    fn unsaved() -> Self {
        WheelAction::Seek
    }
}

#[derive(Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct LyricsConfig {
    #[serde(flatten)]
    pub chrome: PanelChrome,
    pub source: TrackSource,
    pub align: Align,

    #[serde(skip_serializing_if = "Option::is_none")]
    pub font: Option<String>,
    pub bold: bool,
    pub font_size: f32,
    pub line_spacing: f32,
    pub follow: bool,
    #[serde(default = "WheelAction::unsaved")]
    pub wheel: WheelAction,
    pub pre_scroll: bool,
    pub fade_lines: bool,
    pub word_by_word: FollowWords,
    pub word_style: WordStyle,
    /// The line being sung takes the accent color.
    #[serde(skip_serializing_if = "is_false")]
    pub line_accent: bool,
    /// Build brings each word up in the accent color.
    #[serde(skip_serializing_if = "is_false")]
    pub word_accent: bool,
    pub word_dim: f32,
    pub hide_upcoming: bool,
    pub one_line: bool,
    /// Where One Line at a Time puts its line in a box taller than it.
    pub valign: VAlign,
    pub wrap_lines: bool,
    pub intro_rest: bool,
    pub gap_rest: bool,
    pub gap_secs: f32,
    pub dim: f32,
    pub dim_edge: DimEdge,
    pub search_button: bool,
    pub show_name: bool,
    pub hide_notices: bool,
    /// With no track or no lyrics the panel asks for no room, so a Group closes up around it.
    #[serde(skip_serializing_if = "is_false")]
    pub hide_empty: bool,
    pub show_title: bool,
    pub rest_mark: RestMark,
    pub furigana: bool,
    pub translations: bool,
    /// The translation shown when a sheet carries it. Otherwise the sheet's first.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub translation: Option<String>,
    pub voice_colours: bool,
}

impl Default for LyricsConfig {
    fn default() -> Self {
        LyricsConfig {
            chrome: PanelChrome::default(),
            source: TrackSource::default(),
            align: Align::Center,
            font: None,
            bold: false,
            font_size: 18.0,
            line_spacing: 1.9,
            follow: true,
            wheel: WheelAction::default(),
            pre_scroll: true,
            fade_lines: false,
            word_by_word: FollowWords::default(),
            word_style: WordStyle::default(),
            line_accent: false,
            word_accent: false,
            word_dim: 0.6,
            hide_upcoming: false,
            one_line: false,
            valign: VAlign::default(),
            wrap_lines: true,
            intro_rest: false,
            gap_rest: false,
            gap_secs: 5.0,
            dim: 0.0,
            dim_edge: DimEdge::default(),
            search_button: false,
            show_name: false,
            hide_notices: false,
            hide_empty: false,
            show_title: false,
            rest_mark: RestMark::default(),
            furigana: true,
            translations: true,
            translation: None,
            voice_colours: true,
        }
    }
}

fn is_false(flag: &bool) -> bool {
    !*flag
}

pub fn builtin_presets() -> Vec<(&'static str, LyricsConfig)> {
    vec![
        (
            "lyrics-preset-karaoke",
            LyricsConfig {
                word_by_word: FollowWords::Always,
                word_style: WordStyle::Build,
                hide_upcoming: true,
                fade_lines: true,
                bold: true,
                font_size: 24.0,
                dim: 0.35,
                dim_edge: DimEdge::Both,
                ..LyricsConfig::default()
            },
        ),
        (
            "lyrics-preset-teleprompter",
            LyricsConfig {
                word_by_word: FollowWords::Always,
                word_style: WordStyle::Fill,
                dim: 0.5,
                dim_edge: DimEdge::Top,
                line_spacing: 2.4,
                ..LyricsConfig::default()
            },
        ),
        (
            "lyrics-preset-quiet",
            LyricsConfig {
                word_by_word: FollowWords::Off,
                dim: 0.0,
                rest_mark: RestMark::None,
                search_button: false,
                font_size: 15.0,
                line_spacing: 1.5,
                ..LyricsConfig::default()
            },
        ),
    ]
}

/// The button on the empty face.
#[derive(Clone, Copy, Debug, PartialEq)]
enum Offer {
    LookAgain,
    Pick(usize),
    Search,
}

impl Offer {
    /// `search_button` is the panel's own switch. A lookup that found something shows its
    /// button either way, since the user is owed the result.
    fn of(marked: bool, unsure: Option<usize>, search_button: bool) -> Option<Offer> {
        match (marked, unsure) {
            (true, _) => search_button.then_some(Offer::LookAgain),
            (false, Some(count)) => Some(Offer::Pick(count)),
            (false, None) => search_button.then_some(Offer::Search),
        }
    }
}

struct TargetCache {
    key: TrackKey,
    rev: u64,
    built: Option<LyricsTarget>,
    online: bool,
    lookup: bool,
}

pub struct LyricsPanel {
    state: AppState,
    config: LyricsConfig,
    loaded: Option<(Subject, Option<Arc<Lyrics>>, bool)>,
    stale: bool,
    pending: Option<Subject>,
    preview: Option<(Subject, Arc<Lyrics>)>,
    target: Option<TargetCache>,
    generation: u64,
    resolved: ResolvedTrack,
    display: Option<((usize, u64), Arc<Lyrics>)>,
    active_line: Option<usize>,
    asked: Option<Ask>,
    drawn: bool,
    sung: Vec<Sung>,
    turn: Turn,
    positioned: bool,
    pad: Pixels,
    wrap_scroll: ScrollHandle,
    heights: Vec<Pixels>,
    heights_key: Option<u64>,
    glide_to: Option<usize>,
    last_tick: Instant,
    scroll_accum: f32,
    /// Set while the view is where the user scrolled it, and follows again when it runs out.
    browsing: Option<Task<()>>,
    text_scroll: ScrollHandle,
    size_scrub: ScrubState,
    spacing_scrub: ScrubState,
    word_dim_scrub: ScrubState,
    dim_scrub: ScrubState,
    gap_scrub: ScrubState,
    value_edit: panel::ValueEdit,
    empty_size: Size<Pixels>,
    line_box: Pixels,
    blank: bool,
    focus: FocusHandle,
    tab_panel: Option<WeakEntity<TabPanel>>,
    _player_changed: Subscription,
    _selection_changed: Subscription,
    _library_changed: Subscription,
    _lookup_changed: Subscription,
}

impl LyricsPanel {
    pub fn new(state: AppState, config: LyricsConfig, cx: &mut Context<Self>) -> Self {
        let _player_changed =
            crate::player::observe_clock(&state.player, cx, |this: &mut Self, _, cx| {
                if this.tick_wakes(cx) {
                    cx.notify();
                }
            });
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
                this.mark_stale();
                this.target = None;
                cx.notify();
            },
        );

        let _lookup_changed = cx.observe(&state.lyrics_lookup, |_, _, cx| cx.notify());

        rox_panel_api::openers::lyrics_watch(cx.weak_entity().into(), cx);
        LyricsPanel {
            state,
            config,
            loaded: None,
            stale: false,
            pending: None,
            preview: None,
            target: None,
            generation: 0,
            resolved: ResolvedTrack::default(),
            display: None,
            active_line: None,
            asked: None,
            drawn: false,
            sung: Vec::new(),
            turn: Turn::default(),
            positioned: false,
            pad: px(0.),
            wrap_scroll: ScrollHandle::new(),
            heights: Vec::new(),
            heights_key: None,
            glide_to: None,
            last_tick: Instant::now(),
            scroll_accum: 0.0,
            browsing: None,
            text_scroll: ScrollHandle::new(),
            size_scrub: ScrubState::default(),
            spacing_scrub: ScrubState::default(),
            word_dim_scrub: ScrubState::default(),
            dim_scrub: ScrubState::default(),
            gap_scrub: ScrubState::default(),
            value_edit: panel::ValueEdit::default(),
            empty_size: Size::default(),
            line_box: px(0.),
            blank: true,
            focus: cx.focus_handle().tab_stop(true),
            tab_panel: None,
            _player_changed,
            _selection_changed,
            _library_changed,
            _lookup_changed,
        }
    }

    fn live_rev(&self, key: &TrackKey, cx: &App) -> u64 {
        let player = self.state.player.read(cx);
        match player.now_playing() {
            Some(now) if now.live && now.key == *key => player.title_rev().unwrap_or(0),
            _ => 0,
        }
    }

    fn target(&mut self, key: &TrackKey, cx: &App) -> Option<&LyricsTarget> {
        let rev = self.live_rev(key, cx);
        let online = providers::lyrics_online();
        if self.target.as_ref().map(|cache| (&cache.key, cache.rev)) != Some((key, rev)) {
            let song = (rev > 0)
                .then(|| self.state.player.read(cx).live_title())
                .flatten();
            let built =
                rox_services::lyrics::target_for(&self.state.library, key, song.as_ref(), cx);
            self.target = Some(TargetCache {
                key: key.clone(),
                rev,
                built,
                online,
                lookup: rox_services::enrichment::lyrics_available(),
            });
        }

        if let Some(cache) = self.target.as_mut().filter(|cache| cache.online != online) {
            cache.online = online;
            cache.lookup = rox_services::enrichment::lyrics_available();
        }

        self.target.as_ref().and_then(|cache| cache.built.as_ref())
    }

    fn can_sync(&self, key: &TrackKey, cx: &App) -> bool {
        match self.state.player.read(cx).now_playing() {
            Some(now) if now.live && now.key == *key => now.song_from_start,
            _ => true,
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

    fn ensure_loaded(&mut self, subject: &Subject, cx: &mut Context<Self>) {
        let cached = !self.stale && self.loaded.as_ref().map(|(s, ..)| s) == Some(subject);
        if cached || self.pending.as_ref() == Some(subject) {
            return;
        }
        self.pending = Some(subject.clone());
        self.generation += 1;
        let generation = self.generation;
        let subject = subject.clone();

        let linked = rox_services::lyrics::linked_subjects(&self.state.library, &subject, cx);
        cx.spawn(async move |this, cx| {
            let (loaded, marked) = cx
                .background_executor()
                .spawn({
                    let subject = subject.clone();
                    async move {
                        let (loaded, marked) =
                            rox_services::lyrics::find_sheet(&subject, &linked, &lyrics_dir());

                        (loaded.map(Arc::new), marked)
                    }
                })
                .await;
            this.update(cx, |this, cx| {
                if this.generation != generation {
                    return;
                }
                this.pending = None;
                this.stale = false;
                if this.loaded.as_ref().map(|(s, ..)| s) != Some(&subject) {
                    this.rewind();
                }
                this.loaded = Some((subject, loaded, marked));
                cx.notify();
            })
            .ok();
        })
        .detach();
    }

    fn mark_stale(&mut self) {
        self.stale = true;
        self.pending = None;
    }

    fn rewind(&mut self) {
        self.wrap_scroll.set_offset(Default::default());
        self.text_scroll.set_offset(Default::default());
        self.glide_to = None;
        self.browsing = None;
    }

    fn lyrics_for(&self, subject: &Subject) -> Option<&Arc<Lyrics>> {
        if let Some((at, draft)) = &self.preview
            && at == subject
        {
            return Some(draft);
        }

        self.loaded
            .as_ref()
            .filter(|(s, ..)| s == subject)
            .and_then(|(_, lyrics, _)| lyrics.as_ref())
    }

    fn marked_for(&self, subject: &Subject) -> bool {
        self.loaded
            .as_ref()
            .is_some_and(|(s, _, marked)| s == subject && *marked)
    }

    fn display_lyrics(&mut self, raw: &Arc<Lyrics>) -> Arc<Lyrics> {
        let key = (Arc::as_ptr(raw) as usize, self.rest_sig());
        if let Some((cached, lyrics)) = &self.display
            && *cached == key
        {
            return lyrics.clone();
        }
        let woven = weave_rests(
            raw,
            self.config.intro_rest,
            self.config.gap_rest,
            self.config.gap_secs as f64,
        );
        self.display = Some((key, woven.clone()));
        // A line index from the last sheet means nothing in this one.
        self.turn = Turn::default();
        woven
    }

    fn display_arc(&self) -> Option<&Arc<Lyrics>> {
        self.display.as_ref().map(|(_, lyrics)| lyrics)
    }

    fn rest_sig(&self) -> u64 {
        let mut sig = 0u64;
        if self.config.intro_rest {
            sig |= 1;
        }
        if self.config.gap_rest {
            sig |= 2;
        }
        sig | ((self.config.gap_secs.to_bits() as u64) << 32)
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
        let weak = cx.entity().downgrade();
        menu.separator().item(
            PopupMenuItem::new(rox_i18n::t!("lyrics-follow-playback"))
                .checked(self.config.follow)
                .on_click(move |_, _, cx| {
                    let Some(this) = weak.upgrade() else { return };
                    this.update(cx, |this, cx| {
                        this.config.follow = !this.config.follow;
                        cx.notify();
                    });
                }),
        )
    }

    fn open_edit(&mut self, cx: &mut Context<Self>) {
        let Some(key) = self.resolved.get(self.config.source, &self.state, cx) else {
            return;
        };
        let Some(target) = self.target(&key, cx).cloned() else {
            return;
        };
        rox_panel_api::openers::lyrics_edit(self.state.clone(), target, cx);
    }

    /// A strip too short for two lines has nothing to read ahead in.
    fn browsable(&self) -> bool {
        let line_h = line_height(self.config.font_size, self.config.line_spacing);
        let rows = fitting_rows(self.wrap_scroll.bounds().size.height, line_h);

        !self.config.one_line && rows.is_some_and(|rows| rows > 1)
    }

    fn browse(&mut self, hold: Duration, cx: &mut Context<Self>) {
        self.browsing = Some(cx.spawn(async move |this, cx| {
            cx.background_executor().timer(hold).await;
            this.update(cx, |this, cx| this.stop_browsing(cx)).ok();
        }));
        cx.notify();
    }

    fn stop_browsing(&mut self, cx: &mut Context<Self>) {
        self.browsing = None;
        if self.config.follow {
            self.glide_to = Some(self.active_line.unwrap_or(0));
        }
        cx.notify();
    }

    fn walk_lines(&self, steps: i32) -> Option<f64> {
        let lyrics = self.display_arc()?;
        let timed: Vec<f64> = lyrics.lines.iter().filter_map(|line| line.at).collect();
        if timed.is_empty() {
            return None;
        }

        let cursor = self
            .active_line
            .map(|active| {
                lyrics.lines[..=active]
                    .iter()
                    .filter(|line| line.at.is_some())
                    .count() as i32
                    - 1
            })
            .unwrap_or(-1);
        let target = cursor + steps;
        if target < 0 {
            return None;
        }
        Some(timed[(target as usize).min(timed.len() - 1)])
    }

    fn playback_position(&self, key: &TrackKey, cx: &App) -> Option<f64> {
        self.state
            .player
            .read(cx)
            .now_playing()
            .filter(|now| now.key == *key)
            .map(|now| song_clock(now.position_secs, now.song_start_secs))
    }

    fn tick_wakes(&mut self, cx: &mut Context<Self>) -> bool {
        let want = self.tick_wants(cx);
        ask_once(&mut self.asked, &mut self.drawn, want)
    }

    fn tick_wants(&mut self, cx: &mut Context<Self>) -> Option<Ask> {
        let blank = || (None, Vec::new(), Vec::new());
        let Some(key) = self.resolved.get(self.config.source, &self.state, cx) else {
            return (self.loaded.is_some() || self.pending.is_some()).then_some(blank());
        };
        let Some(subject) = self.target(&key, cx).map(|t| t.subject.clone()) else {
            return (self.loaded.is_some() || self.pending.is_some()).then_some(blank());
        };

        if self.loaded.as_ref().map(|(s, ..)| s) != Some(&subject) {
            return (self.pending.as_ref() != Some(&subject)).then_some((
                Some(subject),
                Vec::new(),
                Vec::new(),
            ));
        }
        let lyrics = self.lyrics_for(&subject).cloned()?;
        if !lyrics.synced || !self.can_sync(&key, cx) {
            return None;
        }

        let lyrics = self.display_lyrics(&lyrics);
        let position = self.playback_position(&key, cx);
        let singing = self.singing(&lyrics, position);

        // A paused sheet asks for no frames, so a resume or a seek inside the line wakes the head here.
        let heads = self.heads_at(&lyrics.lines, position, &singing);
        let drawn = self.sung.iter().flat_map(Sung::heads);
        let moved = heads
            .iter()
            .zip(drawn)
            .any(|(head, drawn)| head.is_some() && *head != drawn);
        let behind = moved || !self.sung.iter().map(|sung| &sung.at).eq(&singing);

        behind.then_some((Some(subject), singing, heads))
    }

    /// The lines being sung, as far as this panel shows them: One Line at a Time keeps to the
    /// newest, with no background vocals.
    fn singing(&self, lyrics: &Lyrics, position: Option<f64>) -> Vec<Singing> {
        let Some(position) = position else {
            return Vec::new();
        };

        let mut singing = lyrics::singing(lyrics, position);
        if self.config.one_line {
            let active = active_line(lyrics, position);
            singing.retain(|now| Some(now.line) == active);
        }

        if self.config.one_line || !self.extras().backing {
            singing.retain(|now| now.lit);
            for now in &mut singing {
                now.background.clear();
            }
        }

        singing
    }

    /// How far into its words each sung line is, then each of its background rows, for those
    /// the head follows.
    fn heads_at(
        &self,
        lines: &[Line],
        position: Option<f64>,
        singing: &[Singing],
    ) -> Vec<Option<usize>> {
        let mut heads = Vec::new();
        for now in singing {
            let line = &lines[now.line];
            let until = lyrics::sung_until(lines, now.line);
            let head = |row: &Line, sung: bool, until: Option<f64>| {
                let position = position.filter(|_| sung && self.config.word_by_word.follows(row));
                position.map(|position| lyrics::read_head(row, position, until))
            };

            heads.push(head(line, now.lit, until));
            for (row, state) in line.background.iter().zip(&now.background) {
                heads.push(head(row, *state != Backing::Off, line.end.or(until)));
            }
        }
        heads
    }

    /// Nothing is written until the user confirms a pick.
    fn can_look_up(&self) -> bool {
        self.target.as_ref().is_some_and(|cache| {
            cache.lookup
                || cache
                    .built
                    .as_ref()
                    .is_some_and(|target| target.plugin.is_some())
        })
    }

    fn open_match(&mut self, cx: &mut Context<Self>) {
        let Some(key) = self.resolved.get(self.config.source, &self.state, cx) else {
            return;
        };
        let Some(target) = self.target(&key, cx).cloned() else {
            return;
        };
        let from = cx.weak_entity().into();
        rox_panel_api::openers::lyrics_matcher(self.state.clone(), target, from, cx);
    }

    fn wipe(&mut self, cx: &mut Context<Self>) {
        self.set_none(true, cx);
    }

    fn unmark_none(&mut self, cx: &mut Context<Self>) {
        self.set_none(false, cx);
    }

    /// Wipes before marking, so a failed delete never leaves a marked track with words in it.
    fn set_none(&mut self, on: bool, cx: &mut Context<Self>) {
        let Some(key) = self.resolved.get(self.config.source, &self.state, cx) else {
            return;
        };
        let Some(subject) = self.target(&key, cx).map(|t| t.subject.clone()) else {
            return;
        };

        if !on {
            self.state
                .lyrics_lookup
                .update(cx, |lookup, cx| lookup.forget(&subject, cx));
        }

        let library = self.state.library.clone();
        cx.spawn(async move |_, cx| {
            let done = cx
                .background_executor()
                .spawn({
                    let subject = subject.clone();
                    async move {
                        let dir = lyrics_dir();
                        if on {
                            lyrics::wipe(&subject, Some(&dir))?;
                        }
                        Ok::<(), lyrics::SaveError>(lyrics::set_marked_none(&subject, &dir, on)?)
                    }
                })
                .await;

            // An unmark that fails stays quiet, as it always has. Only a failed wipe gets a line.
            cx.update(|cx| match done {
                Ok(()) => rox_panel_api::openers::lyrics_saved(&subject, &library, cx),
                Err(_) if !on => {}
                Err(e) => {
                    let reason = rox_services::tag_errors::describe_lyrics(&e).to_string();
                    let line = rox_i18n::t!("tag-write-lyrics-wipe-failed", reason = reason);
                    library.update(cx, |library, cx| library.show_status(line, cx));
                }
            })
            .ok();
        })
        .detach();
    }

    pub fn config(&self) -> &LyricsConfig {
        &self.config
    }

    pub fn reload(&mut self, subject: &Subject, cx: &mut Context<Self>) {
        if self.loaded.as_ref().is_some_and(|(s, ..)| s == subject) {
            self.mark_stale();
        }
        cx.notify();
    }

    pub fn set_preview(&mut self, subject: &Subject, text: Option<&str>, cx: &mut Context<Self>) {
        let held = self.preview.as_ref().map(|(at, _)| at.clone());
        if held.as_ref() != Some(subject) && text.is_none() {
            return;
        }
        let draft = text.map(|text| (subject.clone(), Arc::new(sheet(text.to_string()))));

        let swapped = draft.as_ref().map(|(at, _)| at) != held.as_ref();
        if swapped && self.showing() == Some(subject) {
            self.rewind();
        }
        self.preview = draft;
        cx.notify();
    }

    fn showing(&self) -> Option<&Subject> {
        self.target
            .as_ref()
            .and_then(|cache| cache.built.as_ref())
            .map(|target| &target.subject)
    }
}

impl PanelSettings for LyricsPanel {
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
        &[("Content", icons::FILE_TEXT)]
    }

    fn page_body(
        &mut self,
        _page: &'static str,
        q: &Query,
        _window: &mut Window,
        cx: &mut Context<Self>,
    ) -> PageBody {
        let rest_on = self.config.intro_rest || self.config.gap_rest;
        let follow = self.config.follow;
        let (one_line, valign) = (self.config.one_line, self.config.valign);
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
            let rows = align_rows(
                rows,
                self.config.align,
                |this: &mut Self, align, cx| {
                    this.config.align = align;
                    cx.notify();
                },
                cx,
            );
            rows.keyed(
                "lyrics-follow-playback",
                &["track", "sync", "playback"],
                panel::toggle(
                    self.config.follow,
                    |this: &mut Self, on, cx| {
                        this.config.follow = on;
                        cx.notify();
                    },
                    cx,
                ),
            )
            .when(follow, |rows| {
                rows.keyed(
                    "lyrics-wheel",
                    &["scroll", "mouse", "seek", "browse", "read ahead"],
                    panel::choices_shared(
                        &[
                            (rox_i18n::t!("lyrics-wheel-browse"), WheelAction::Browse),
                            (rox_i18n::t!("lyrics-wheel-seek"), WheelAction::Seek),
                        ],
                        self.config.wheel,
                        |this: &mut Self, wheel, cx| {
                            this.config.wheel = wheel;
                            cx.notify();
                        },
                        cx,
                    ),
                )
            })
            .keyed(
                "lyrics-always-centered",
                &["scroll", "pad", "middle"],
                panel::toggle(
                    self.config.pre_scroll,
                    |this: &mut Self, on, cx| {
                        this.config.pre_scroll = on;
                        cx.notify();
                    },
                    cx,
                ),
            )
            .keyed(
                "lyrics-fade-lines-in",
                &["fade", "opacity"],
                panel::toggle(
                    self.config.fade_lines,
                    |this: &mut Self, on, cx| {
                        this.config.fade_lines = on;
                        cx.notify();
                    },
                    cx,
                ),
            )
            .keyed(
                "lyrics-build-word-by-word",
                &["karaoke", "read head", "synced"],
                panel::choices_shared(
                    &[
                        (rox_i18n::t!("lyrics-follow-words-off"), FollowWords::Off),
                        (
                            rox_i18n::t!("lyrics-follow-words-synced"),
                            FollowWords::Synced,
                        ),
                        (
                            rox_i18n::t!("lyrics-follow-words-always"),
                            FollowWords::Always,
                        ),
                    ],
                    self.config.word_by_word,
                    |this: &mut Self, follow, cx| {
                        this.config.word_by_word = follow;
                        cx.notify();
                    },
                    cx,
                ),
            )
            .keyed(
                "lyrics-read-head-style",
                &["fill", "build", "karaoke"],
                panel::choices_shared(
                    &[
                        (rox_i18n::t!("lyrics-head-fill"), WordStyle::Fill),
                        (rox_i18n::t!("lyrics-head-build"), WordStyle::Build),
                    ],
                    self.config.word_style,
                    |this: &mut Self, style, cx| {
                        this.config.word_style = style;
                        cx.notify();
                    },
                    cx,
                ),
            )
            .keyed(
                "lyrics-line-accent",
                &["color", "highlight", "active"],
                panel::toggle(
                    self.config.line_accent,
                    |this: &mut Self, on, cx| {
                        this.config.line_accent = on;
                        cx.notify();
                    },
                    cx,
                ),
            )
            .keyed(
                "lyrics-word-accent",
                &["build", "color", "highlight", "karaoke"],
                panel::toggle(
                    self.config.word_accent,
                    |this: &mut Self, on, cx| {
                        this.config.word_accent = on;
                        cx.notify();
                    },
                    cx,
                ),
            )
            .keyed(
                "lyrics-unsung-dim",
                &["dim", "brightness"],
                settings_ui::scalar(
                    &self.word_dim_scrub,
                    &self.value_edit,
                    self.config.word_dim * 100.0,
                    settings_ui::span(0., 100., "%").hard(),
                    |this: &mut Self, value, cx| {
                        this.config.word_dim = value / 100.0;
                        cx.notify();
                    },
                    cx,
                ),
            )
            .keyed(
                "lyrics-hide-upcoming",
                &["reveal", "spoiler"],
                panel::toggle(
                    self.config.hide_upcoming,
                    |this: &mut Self, on, cx| {
                        this.config.hide_upcoming = on;
                        cx.notify();
                    },
                    cx,
                ),
            )
            .keyed(
                "lyrics-one-line",
                &["single", "current", "subtitle"],
                panel::toggle(
                    self.config.one_line,
                    |this: &mut Self, on, cx| {
                        this.config.one_line = on;
                        cx.notify();
                    },
                    cx,
                ),
            )
            .when(one_line, |rows| {
                valign_rows(
                    rows,
                    valign,
                    |this: &mut Self, valign, cx| {
                        this.config.valign = valign;
                        cx.notify();
                    },
                    cx,
                )
            })
            .keyed(
                "lyrics-wrap-lines",
                &["wrap", "line breaks"],
                panel::toggle(
                    self.config.wrap_lines,
                    |this: &mut Self, on, cx| {
                        this.config.wrap_lines = on;
                        cx.notify();
                    },
                    cx,
                ),
            )
            .keyed(
                "lyrics-furigana",
                &["ruby", "reading", "kanji", "xlrc"],
                panel::toggle(
                    self.config.furigana,
                    |this: &mut Self, on, cx| {
                        this.config.furigana = on;
                        cx.notify();
                    },
                    cx,
                ),
            )
            .keyed(
                "lyrics-translations",
                &["translation", "language", "romanization", "xlrc"],
                panel::toggle(
                    self.config.translations,
                    |this: &mut Self, on, cx| {
                        this.config.translations = on;
                        cx.notify();
                    },
                    cx,
                ),
            )
            .keyed(
                "lyrics-voice-colours",
                &["voice", "duet", "singer", "color", "xlrc"],
                panel::toggle(
                    self.config.voice_colours,
                    |this: &mut Self, on, cx| {
                        this.config.voice_colours = on;
                        cx.notify();
                    },
                    cx,
                ),
            )
            .keyed(
                "lyrics-lead-in-rest",
                &["intro", "rest", "pause"],
                panel::toggle(
                    self.config.intro_rest,
                    |this: &mut Self, on, cx| {
                        this.config.intro_rest = on;
                        cx.notify();
                    },
                    cx,
                ),
            )
            .keyed(
                "lyrics-rest-in-gaps",
                &["instrumental", "gap", "pause"],
                panel::toggle(
                    self.config.gap_rest,
                    |this: &mut Self, on, cx| {
                        this.config.gap_rest = on;
                        cx.notify();
                    },
                    cx,
                ),
            )
            .when(rest_on, |rows| {
                rows.keyed(
                    "lyrics-gap-threshold",
                    &["seconds", "duration"],
                    settings_ui::scalar(
                        &self.gap_scrub,
                        &self.value_edit,
                        self.config.gap_secs,
                        settings_ui::span(GAP_MIN, GAP_MAX, "s"),
                        |this: &mut Self, value, cx| {
                            this.config.gap_secs = value;
                            cx.notify();
                        },
                        cx,
                    ),
                )
            })
            .keyed(
                "lyrics-line-falloff",
                &["dim", "fade"],
                settings_ui::scalar(
                    &self.dim_scrub,
                    &self.value_edit,
                    self.config.dim * 100.0,
                    settings_ui::span(0., 100., "%").hard(),
                    |this: &mut Self, value, cx| {
                        this.config.dim = value / 100.0;
                        cx.notify();
                    },
                    cx,
                ),
            )
            .keyed(
                "lyrics-falloff-edge",
                &["top", "bottom", "both"],
                panel::choices_shared(
                    &[
                        (rox_i18n::t!("lyrics-edge-top"), DimEdge::Top),
                        (rox_i18n::t!("lyrics-edge-bottom"), DimEdge::Bottom),
                        (rox_i18n::t!("choice-both"), DimEdge::Both),
                    ],
                    self.config.dim_edge,
                    |this: &mut Self, edge, cx| {
                        this.config.dim_edge = edge;
                        cx.notify();
                    },
                    cx,
                ),
            )
            .keyed(
                "lyrics-search-button",
                &["lookup", "online"],
                panel::toggle(
                    self.config.search_button,
                    |this: &mut Self, on, cx| {
                        this.config.search_button = on;
                        cx.notify();
                    },
                    cx,
                ),
            )
            .keyed(
                "lyrics-show-song-name",
                &["title", "artist", "name"],
                panel::toggle(
                    self.config.show_name,
                    |this: &mut Self, on, cx| {
                        this.config.show_name = on;
                        cx.notify();
                    },
                    cx,
                ),
            )
            .keyed(
                "lyrics-hide-notices",
                &["empty", "no lyrics", "no track", "overlay"],
                panel::toggle(
                    self.config.hide_notices,
                    |this: &mut Self, on, cx| {
                        this.config.hide_notices = on;
                        cx.notify();
                    },
                    cx,
                ),
            )
            .keyed(
                "lyrics-hide-empty",
                &["empty", "fold", "collapse", "no lyrics", "room"],
                panel::toggle(
                    self.config.hide_empty,
                    |this: &mut Self, on, cx| {
                        this.config.hide_empty = on;
                        cx.notify();
                    },
                    cx,
                ),
            )
            .keyed(
                "lyrics-title-unsynced",
                &["title", "plain"],
                panel::toggle(
                    self.config.show_title,
                    |this: &mut Self, on, cx| {
                        this.config.show_title = on;
                        cx.notify();
                    },
                    cx,
                ),
            )
            .keyed(
                "lyrics-rest-marker",
                &["note", "dots", "none"],
                panel::choices_shared(
                    &[
                        (rox_i18n::t!("lyrics-mark-note"), RestMark::Note),
                        (rox_i18n::t!("lyrics-mark-dots"), RestMark::Dots),
                        (rox_i18n::t!("shader-pick-none"), RestMark::None),
                    ],
                    self.config.rest_mark,
                    |this: &mut Self, mark, cx| {
                        this.config.rest_mark = mark;
                        cx.notify();
                    },
                    cx,
                ),
            )
        }))
    }

    fn has_own_font(&self) -> bool {
        true
    }

    fn appearance_section(
        &mut self,
        q: &Query,
        _window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Vec<Section> {
        let reset = settings_ui::small_button(
            rox_i18n::t!("panel-reset"),
            icons::REFRESH_CW,
            false,
            cx.listener(|this, _, _, cx| {
                let default = LyricsConfig::default();
                this.config.font = default.font;
                this.config.bold = default.bold;
                this.config.font_size = default.font_size;
                this.config.line_spacing = default.line_spacing;
                cx.notify();
            }),
        );
        vec![Section::new(
            q,
            icons::A_LARGE_SMALL,
            rox_i18n::t!("lyrics-title"),
            Some(reset.into_any_element()),
            |rows| {
                rows.keyed(
                    "panel-font",
                    &["typeface", "family"],
                    panel::font_picker(
                        "lyrics-font",
                        self.config.font.clone(),
                        |this: &mut Self, font, cx| {
                            this.config.font = font;
                            cx.notify();
                        },
                        cx,
                    ),
                )
                .keyed(
                    "lyrics-bold",
                    &["weight", "thick"],
                    panel::toggle(
                        self.config.bold,
                        |this: &mut Self, on, cx| {
                            this.config.bold = on;
                            cx.notify();
                        },
                        cx,
                    ),
                )
                .keyed(
                    "lyrics-text-size",
                    &["font size", "scale"],
                    settings_ui::scalar(
                        &self.size_scrub,
                        &self.value_edit,
                        self.config.font_size,
                        settings_ui::span(FONT_MIN, FONT_MAX, "px"),
                        |this: &mut Self, value, cx| {
                            this.config.font_size = value;
                            cx.notify();
                        },
                        cx,
                    ),
                )
                .keyed(
                    "lyrics-line-spacing",
                    &["leading", "gap"],
                    settings_ui::scalar(
                        &self.spacing_scrub,
                        &self.value_edit,
                        self.config.line_spacing,
                        settings_ui::span(SPACING_MIN, SPACING_MAX, "x").decimals(1),
                        |this: &mut Self, value, cx| {
                            this.config.line_spacing = value;
                            cx.notify();
                        },
                        cx,
                    ),
                )
            },
        )]
    }
}

impl EventEmitter<PanelEvent> for LyricsPanel {}

impl Focusable for LyricsPanel {
    fn focus_handle(&self, _cx: &App) -> FocusHandle {
        self.focus.clone()
    }
}

impl Panel for LyricsPanel {
    fn panel_name(&self) -> &'static str {
        "lyrics"
    }

    rox_panel_api::opens_settings!();

    fn title(&mut self, _window: &mut Window, _cx: &mut Context<Self>) -> impl IntoElement {
        panel::title_text(
            self.config.chrome.title.as_deref(),
            rox_i18n::t!("lyrics-title"),
        )
    }

    fn tab_name(&self, _cx: &App) -> Option<SharedString> {
        self.config.chrome.title.clone().map(SharedString::from)
    }

    fn locked(&self, _cx: &App) -> bool {
        self.config.chrome.locked
    }

    fn max_size(&self, cx: &App) -> gpui::Size<Pixels> {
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

    fn title_suffix(
        &mut self,
        _window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Option<impl IntoElement> {
        let key = self.resolved.get(self.config.source, &self.state, cx)?;
        self.target(&key, cx)?;
        let weak = cx.entity().downgrade();
        Some(settings_ui::icon_button(
            icons::PENCIL,
            false,
            move |_, _, cx| {
                let Some(this) = weak.upgrade() else { return };
                this.update(cx, |this, cx| this.open_edit(cx));
            },
        ))
    }

    fn inner_padding(&self, _cx: &App) -> bool {
        false
    }

    fn min_size(&self, _cx: &App) -> gpui::Size<Pixels> {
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
        let menu = menu.separator();
        let weak = cx.entity().downgrade();
        let menu = menu.item(
            PopupMenuItem::new(rox_i18n::t!("lyrics-edit-lyrics"))
                .icon(Icon::default().path(icons::PENCIL))
                .on_click(move |_, _, cx| {
                    let Some(this) = weak.upgrade() else { return };
                    this.update(cx, |this, cx| this.open_edit(cx));
                }),
        );
        let menu = if self.can_look_up() {
            let weak = cx.entity().downgrade();
            menu.item(
                PopupMenuItem::new(rox_i18n::t!("lyrics-find-online"))
                    .icon(Icon::default().path(icons::DOWNLOAD))
                    .on_click(move |_, _, cx| {
                        let Some(this) = weak.upgrade() else { return };
                        this.update(cx, |this, cx| this.open_match(cx));
                    }),
            )
        } else {
            menu
        };

        let subject = self
            .resolved
            .get(self.config.source, &self.state, cx)
            .and_then(|key| self.target(&key, cx))
            .map(|target| target.subject.clone());
        let languages = subject
            .as_ref()
            .and_then(|subject| self.lyrics_for(subject))
            .map(|lyrics| lyrics.languages())
            .unwrap_or_default();
        let menu = match languages.is_empty() {
            true => menu,
            false => translation_flyout(menu, languages, &cx.entity(), window, cx),
        };
        let menu = match subject {
            Some(subject) if self.lyrics_for(&subject).is_some() => {
                let weak = cx.entity().downgrade();
                menu.item(
                    PopupMenuItem::new(rox_i18n::t!("lyrics-wipe-lyrics"))
                        .icon(Icon::default().path(icons::TRASH))
                        .on_click(move |_, _, cx| {
                            let Some(this) = weak.upgrade() else { return };
                            this.update(cx, |this, cx| this.wipe(cx));
                        }),
                )
            }
            Some(subject) => {
                let marked = lyrics::marked_none(&subject, Some(&lyrics_dir()));
                let weak = cx.entity().downgrade();
                menu.item(
                    PopupMenuItem::new(rox_i18n::t!("lyrics-no-lyrics-track"))
                        .icon(Icon::default().path(icons::MINUS))
                        .checked(marked)
                        .on_click(move |_, _, cx| {
                            let Some(this) = weak.upgrade() else { return };
                            this.update(cx, |this, cx| {
                                if marked {
                                    this.unmark_none(cx);
                                } else {
                                    this.wipe(cx);
                                }
                            });
                        }),
                )
            }
            None => menu,
        };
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
                LyricsPanel::new(state, config, cx)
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

type Ask = (Option<Subject>, Vec<Singing>, Vec<Option<usize>>);

fn ask_once(asked: &mut Option<Ask>, drawn: &mut bool, want: Option<Ask>) -> bool {
    let Some(want) = want else {
        *asked = None;
        return false;
    };
    let fresh = match asked {
        Some((subject, singing, heads)) if *subject == want.0 && *singing == want.1 => {
            *heads != want.2 && *drawn
        }
        _ => true,
    };
    if fresh {
        *asked = Some(want);
        *drawn = false;
    }
    fresh
}

impl Render for LyricsPanel {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let chrome = self.config.chrome.clone();

        let focus = self.focus.clone();
        panel::themed(&chrome, || self.body(window, cx).track_focus(&focus))
    }
}

impl LyricsPanel {
    fn body(&mut self, window: &mut Window, cx: &mut Context<Self>) -> Div {
        self.drawn = true;
        div()
            .size_full()
            .flex()
            .flex_col()
            .bg(palette::bg_root())
            .when_some(self.config.font.clone(), |d, font| d.font_family(font))
            .when(self.config.bold, |d| d.font_weight(FontWeight::BOLD))
            .child(self.content(window, cx).flex_1().min_h_0())
    }

    fn line_box_probe(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let weak = cx.entity().downgrade();
        canvas(
            move |bounds: Bounds<Pixels>, _, cx| {
                if let Some(this) = weak.upgrade() {
                    this.update(cx, |this, cx| {
                        if this.line_box != bounds.size.height {
                            this.line_box = bounds.size.height;
                            cx.notify();
                        }
                    });
                }
            },
            |_, _, _, _| {},
        )
        .absolute()
        .size_full()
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

    fn content(&mut self, window: &mut Window, cx: &mut Context<Self>) -> Div {
        let Some(key) = self.resolved.get(self.config.source, &self.state, cx) else {
            self.set_blank(true, cx);
            return if self.config.show_name || self.config.hide_notices {
                div().size_full()
            } else {
                placeholder(rox_i18n::t!("content-no-track"))
            };
        };

        let Some(subject) = self.target(&key, cx).map(|t| t.subject.clone()) else {
            return self.empty_face(&key, None, cx);
        };

        self.ensure_loaded(&subject, cx);
        let Some(lyrics) = self.lyrics_for(&subject).cloned() else {
            // A load keeps the size it had, so the column doesn't jump while lyrics arrive.
            return if self.pending.as_ref() == Some(&subject) {
                loading()
            } else {
                self.empty_face(&key, Some(&subject), cx)
            };
        };

        self.set_blank(false, cx);
        if lyrics.synced && self.can_sync(&key, cx) {
            self.synced_face(&key, &lyrics, window, cx)
        } else {
            self.plain_face(&key, &lyrics, cx)
        }
    }

    fn empty_face(
        &mut self,
        key: &TrackKey,
        subject: Option<&Subject>,
        cx: &mut Context<Self>,
    ) -> Div {
        self.set_blank(true, cx);
        let align = self.config.align;

        let inline =
            self.empty_size.height > px(0.) && self.empty_size.height < px(EMPTY_INLINE_MAX_H);
        let marked = subject.is_some_and(|subject| self.marked_for(subject));

        let unsure = subject.and_then(|subject| self.state.lyrics_lookup.read(cx).unsure(subject));
        let offer = subject
            .filter(|_| self.can_look_up())
            .and_then(|_| Offer::of(marked, unsure, self.config.search_button));
        let button = offer.map(|offer| match offer {
            Offer::LookAgain => settings_ui::small_button(
                rox_i18n::t!("lyrics-look-again"),
                icons::REFRESH_CW,
                false,
                cx.listener(|this, _, _, cx| this.unmark_none(cx)),
            ),

            // The count is on the button because the notice line can be switched off.
            Offer::Pick(count) => settings_ui::small_button(
                rox_i18n::t!("lyrics-pick-match", count = count as u64),
                icons::DOWNLOAD,
                false,
                cx.listener(|this, _, _, cx| this.open_match(cx)),
            ),

            Offer::Search => settings_ui::small_button(
                rox_i18n::t!("lyrics-search-online"),
                icons::DOWNLOAD,
                false,
                cx.listener(|this, _, _, cx| this.open_match(cx)),
            ),
        });
        let name = self
            .config
            .show_name
            .then(|| self.track_name(key, cx))
            .filter(|name| !name.is_empty());

        let face = div()
            .size_full()
            .relative()
            .flex()
            .gap(tokens::SPACE_SM)
            .p(tokens::SPACE_MD);

        let face = if inline {
            justify(face.flex_row().items_center(), align)
        } else {
            items(face.flex_col().justify_center(), align)
        };
        let show_notice = name.is_none() && !self.config.hide_notices;
        face.when_some(name, |d, name| {
            d.child(
                div()
                    .max_w_full()
                    .truncate()
                    .text_color(palette::text_bright())
                    .child(name),
            )
        })
        .when(show_notice, |d| {
            let notice = if marked {
                rox_i18n::t!("lyrics-marked-notice")
            } else if matches!(offer, Some(Offer::Pick(_))) {
                rox_i18n::t!("lyrics-unsure-notice")
            } else {
                rox_i18n::t!("lyrics-no-lyrics-notice")
            };
            d.child(div().text_color(palette::text_faint()).child(notice))
        })
        .when_some(button, |d, button| d.child(button))
        .child(
            canvas(
                {
                    let weak = cx.entity().downgrade();
                    move |bounds: Bounds<Pixels>, _, cx| {
                        if let Some(this) = weak.upgrade() {
                            this.update(cx, |this, cx| {
                                if this.empty_size != bounds.size {
                                    this.empty_size = bounds.size;
                                    cx.notify();
                                }
                            });
                        }
                    }
                },
                |_, _, _, _| {},
            )
            .absolute()
            .size_full(),
        )
    }

    fn track_name(&self, key: &TrackKey, cx: &App) -> SharedString {
        let meta = self.live_meta(key, cx);
        let (title, artist) = meta.map(|m| (m.title, m.artist)).unwrap_or_default();
        let title = if title.is_empty() {
            key.path
                .file_stem()
                .map(|s| s.to_string_lossy().into_owned())
                .unwrap_or_default()
        } else {
            title
        };
        if artist.is_empty() {
            title.into()
        } else {
            format!("{title} - {artist}").into()
        }
    }

    fn synced_face(
        &mut self,
        key: &TrackKey,
        lyrics: &Arc<Lyrics>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Div {
        let lyrics = self.display_lyrics(lyrics);
        let position = self.playback_position(key, cx);
        let active = position.and_then(|secs| active_line(&lyrics, secs));
        self.active_line = active;
        self.positioned = position.is_some();

        let dt = self.last_tick.elapsed().as_secs_f32().min(0.05);
        self.last_tick = Instant::now();
        let mut animating = false;
        let one_line = self.config.one_line;

        let still = rox_core::settings::reduce_motion();
        animating |= self.follow_singing(&lyrics, position, dt, still, cx);

        self.pad = self.pad_height(line_height(self.config.font_size, self.config.line_spacing));

        if one_line {
            self.glide_to = None;
        } else if self.config.follow
            && self.browsing.is_none()
            && let Some(active) = active
        {
            self.glide_to = Some(active);
        }
        if let Some(row) = self.glide_to {
            let arrived = match self.center_target(row) {
                Some(target) if still => {
                    panel::glide_snap_axis(&self.wrap_scroll, Axis::Vertical, target)
                }

                Some(target) => {
                    !panel::glide_step_axis(&self.wrap_scroll, Axis::Vertical, target, dt)
                }

                None => false,
            };

            if arrived || row >= lyrics.lines.len() {
                self.glide_to = None;
            } else {
                animating = true;
            }
        }
        if animating {
            window.request_animation_frame();
        }

        let pad = self.pad;
        let now = Instant::now();
        let progress = match one_line {
            true => {
                let shown = one_line_shown(active, self.positioned, lyrics.lines.len());
                self.turn.show(shown, now, still);
                self.turn.progress(now)
            }
            false => None,
        };
        if progress.is_some() {
            window.request_animation_frame();
        }

        let only = one_line.then(|| self.turn.shown.map_or(0..0, |ix| ix..ix + 1));
        let rows = self.line_rows(only, false, cx);
        let wheel_rests = self.config.follow
            && self.positioned
            && self.config.wheel == WheelAction::Browse
            && !self.browsable();
        let lines = if one_line {
            // A new line rises into place and fades in while the last one rises out, by the
            // distance and on the curve the scrolling list moves a line.
            let travel = px(line_height(self.config.font_size, self.config.line_spacing));
            let p = progress.unwrap_or(1.0);
            let leaving = match (progress, self.turn.from) {
                (Some(_), Some(from)) if from < lyrics.lines.len() => {
                    Some(self.line_rows(Some(from..from + 1), true, cx))
                }

                _ => None,
            };

            let valign = self.config.valign;
            justify_v(div().size_full().relative().flex().flex_col(), valign)
                .overflow_hidden()
                .when_some(leaving, |d, rows| {
                    d.child(
                        justify_v(div().absolute().size_full().flex().flex_col(), valign)
                            .top(-travel * p)
                            .opacity((1.0 - p * LEAVING_RUSH).max(0.0))
                            .children(rows),
                    )
                })
                .child(
                    div()
                        .w_full()
                        .relative()
                        .flex()
                        .flex_col()
                        .top(travel * (1.0 - p))
                        .opacity(p)
                        .children(rows),
                )
                .child(self.line_box_probe(cx))
                .into_any_element()
        } else {
            div()
                .id("lyrics-lines")
                .size_full()
                .overflow_y_scroll()
                .when(wheel_rests, |d| d.overflow_hidden())
                .track_scroll(&self.wrap_scroll)
                .flex()
                .flex_col()
                // The pads are children 0 and last, so line ix is child ix + 1.
                .child(div().flex_none().h(pad))
                .children(rows)
                .child(div().flex_none().h(pad))
                .into_any_element()
        };
        div()
            .size_full()
            .on_scroll_wheel(cx.listener(|this, event: &ScrollWheelEvent, _, cx| {
                if !this.config.follow || !this.positioned {
                    return;
                }
                let lines = match event.delta {
                    ScrollDelta::Lines(lines) => lines.y,
                    ScrollDelta::Pixels(pixels) => f32::from(pixels.y) / 20.0,
                };
                if lines == 0.0 {
                    return;
                }

                // The list scrolls itself ahead of this handler, so a glide in progress lets go of it.
                if this.config.wheel == WheelAction::Browse {
                    if this.browsable() {
                        this.glide_to = None;
                        this.browse(BROWSE_HOLD, cx);
                    }
                    return;
                }

                this.scroll_accum += lines;
                let mut steps = 0i32;
                while this.scroll_accum <= -SCROLL_STEP_LINES {
                    this.scroll_accum += SCROLL_STEP_LINES;
                    steps += 1;
                }
                while this.scroll_accum >= SCROLL_STEP_LINES {
                    this.scroll_accum -= SCROLL_STEP_LINES;
                    steps -= 1;
                }
                if steps == 0 {
                    return;
                }
                if let Some(at) = this.walk_lines(steps) {
                    this.state.player.read(cx).seek_to(at);
                    cx.notify();
                }
            }))
            .child(lines)
    }

    /// Moves every sung line's fade, heads and rising words on, and says whether any of them
    /// still needs frames.
    fn follow_singing(
        &mut self,
        lyrics: &Lyrics,
        position: Option<f64>,
        dt: f32,
        still: bool,
        cx: &App,
    ) -> bool {
        let singing = self.singing(lyrics, position);
        let mut heads = self.heads_at(&lyrics.lines, position, &singing).into_iter();

        let playing = self.state.player.read(cx).is_playing();
        let fades = self.config.fade_lines && !still;
        let build = self.config.word_style == WordStyle::Build;
        let ruby = self.extras().ruby && !self.config.one_line;
        let lasting = match self.config.word_accent {
            true => WORD_RISE_SECS + WORD_SETTLE_SECS,
            false => WORD_RISE_SECS,
        };

        let mut animating = false;
        let mut last = std::mem::take(&mut self.sung);
        for now in singing {
            let line = &lyrics.lines[now.line];
            let mut sung = match last.iter().position(|sung| sung.at.line == now.line) {
                Some(ix) => last.swap_remove(ix),
                None => Sung::default(),
            };

            if !fades {
                sung.fade = 1.0;
            } else if !now.lit {
                sung.fade = 0.0;
            } else if sung.fade < 1.0 {
                sung.fade = (sung.fade + dt / FADE_SECS).min(1.0);
                animating |= sung.fade < 1.0;
            }

            // A background row that hasn't come in yet has nothing to move until the clock
            // says it's sung.
            let states = now.background.iter().map(|state| *state == Backing::Sung);
            let rows = line.background.iter().zip(states);

            sung.rows
                .resize_with(1 + now.background.len(), Default::default);
            for (words, (row, moves)) in sung
                .rows
                .iter_mut()
                .zip(std::iter::once((line, true)).chain(rows))
            {
                words.head = heads.next().flatten();
                animating |=
                    playing && moves && words.head.is_some_and(|head| head < row.text.len());
                animating |= words.track_rise(row, build, ruby, lasting) && !still;
            }

            sung.at = now;
            self.sung.push(sung);
        }

        animating
    }

    /// The handle records bounds during prepaint, before the scroll offset applies. Don't
    /// subtract the offset again: the glide feeds on its own output and runs off the end.
    fn center_target(&self, ix: usize) -> Option<Pixels> {
        let view = self.wrap_scroll.bounds();
        let item = self.wrap_scroll.bounds_for_item(ix + 1)?;
        let origin = item.top() - view.top();

        panel::glide_target_at(&self.wrap_scroll, Axis::Vertical, origin, item.size.height)
    }

    /// Readings, translations and background vocals on the scrolling face, each dropped where
    /// the panel is too short to hold one whole row with it, as in a strip beside the transport.
    fn extras(&self) -> Extras {
        let fit = extras_fit(
            f32::from(self.wrap_scroll.bounds().size.height),
            self.config.font_size,
            self.config.line_spacing,
        );

        Extras {
            ruby: self.config.furigana && fit.ruby,
            translation: self.config.translations && fit.translation,
            backing: fit.backing,
        }
    }

    fn pad_height(&self, line_h: f32) -> Pixels {
        if !self.config.pre_scroll {
            return px(0.);
        }
        let viewport = self.wrap_scroll.bounds().size.height;

        if viewport > px(0.) {
            viewport / 2.0
        } else {
            px(line_h * 12.0)
        }
    }

    fn measure_rows(&mut self, lyrics: &Arc<Lyrics>) {
        let key = {
            let mut hash = std::collections::hash_map::DefaultHasher::new();
            use std::hash::{Hash, Hasher};
            (Arc::as_ptr(lyrics) as usize).hash(&mut hash);
            self.config.font_size.to_bits().hash(&mut hash);
            self.config.line_spacing.to_bits().hash(&mut hash);
            self.config.wrap_lines.hash(&mut hash);
            self.extras().hash(&mut hash);
            self.config.translation.hash(&mut hash);
            f32::from(self.wrap_scroll.bounds().size.width)
                .to_bits()
                .hash(&mut hash);
            hash.finish()
        };
        if self.heights_key != Some(key) {
            self.heights_key = Some(key);
            self.heights.clear();
        }

        // The pads are children 0 and last, so line ix is child ix + 1.
        let count = lyrics.lines.len();
        if self.heights.len() < count {
            self.heights.resize(count, px(0.));
        }
        for ix in 0..count {
            if let Some(bounds) = self.wrap_scroll.bounds_for_item(ix + 1) {
                self.heights[ix] = bounds.size.height;
            }
        }
    }

    fn visible_lines(&self, count: usize) -> Option<Range<usize>> {
        let viewport = self.wrap_scroll.bounds().size.height;
        if viewport <= px(0.) || self.heights.len() < count {
            return None;
        }
        if self.heights.iter().take(count).any(|h| *h <= px(0.)) {
            return None;
        }

        let scrolled = -self.wrap_scroll.offset().y;
        let from = scrolled - viewport * OVERSCAN;
        let to = scrolled + viewport * (1.0 + OVERSCAN);

        let mut first = count;
        let mut last = 0;
        let mut top = self.pad;
        for (ix, height) in self.heights.iter().take(count).enumerate() {
            if top + *height >= from && top <= to {
                first = first.min(ix);
                last = ix;
            }
            top += *height;
        }

        (first <= last).then_some(first..last + 1)
    }

    /// `outgoing` draws the one-line face's leaving line as it last showed: active, whole and
    /// past its fade, with no word head, since the head belongs to the line coming in.
    fn line_rows(
        &mut self,
        only: Option<Range<usize>>,
        outgoing: bool,
        cx: &mut Context<Self>,
    ) -> Vec<AnyElement> {
        let Some(lyrics) = self.display_arc().cloned() else {
            return Vec::new();
        };

        let rich = only.is_none();

        // The one-line face builds just its rows, with no scroll list to measure them in.
        // Its spacing is the tightest, since it only parts the wrapped rows of one line.
        let (range, built, spacing, line_box) = match only {
            Some(range) => (range, None, SPACING_MIN, Some(self.line_box)),
            None => {
                self.measure_rows(&lyrics);
                (
                    0..lyrics.lines.len(),
                    self.visible_lines(lyrics.lines.len()),
                    self.config.line_spacing,
                    None,
                )
            }
        };
        let active = match outgoing {
            true => Some(range.start),
            false => self.active_line,
        };
        let sung_rows = match outgoing {
            true => Vec::new(),
            false => self.sung.clone(),
        };
        let align = self.config.align;
        let text_align = text_align(align);
        let font = self.config.font_size;
        let line_h = line_height(font, spacing);
        let clamp = line_box.and_then(|height| fitting_rows(height, line_h));
        let fade_lines = self.config.fade_lines;
        let word_style = self.config.word_style;
        let word_dim = self.config.word_dim;
        let wrap = self.config.wrap_lines;
        let positioned = self.positioned;
        let dim = self.config.dim;
        let dim_edge = self.config.dim_edge;
        let rest_mark = self.config.rest_mark.str();

        // One Line at a Time shows the base text alone.
        let extras = self.extras();
        let ruby_on = rich && extras.ruby;
        let languages = lyrics.languages();
        let lang = match rich && extras.translation {
            true => shown_language(&languages, self.config.translation.as_deref()),
            false => None,
        };
        let voices = match self.config.voice_colours {
            true => voice_order(&lyrics),
            false => Vec::new(),
        };

        // Read from the middle of the view, a line scrolled to isn't dimmed for its distance from
        // the one being sung.
        let browsed = self.browsing.as_ref().and_then(|_| {
            let view = self.wrap_scroll.bounds().size.height;
            middle_line(
                &self.heights,
                self.pad,
                view / 2.0 - self.wrap_scroll.offset().y,
            )
        });
        let browsing = self.browsing.is_some();
        let falloff_from = browsed.or(active).or_else(|| {
            positioned.then(|| {
                lyrics
                    .lines
                    .iter()
                    .position(|line| line.at.is_some())
                    .unwrap_or(0)
            })
        });

        let now = Instant::now();
        let still = rox_core::settings::reduce_motion();
        let glowing = self.config.word_accent && !still;

        let heights = std::mem::take(&mut self.heights);
        let rows = range
            .map(|ix| {
                if built.as_ref().is_some_and(|built| !built.contains(&ix)) {
                    return div()
                        .flex_none()
                        .h(heights.get(ix).copied().unwrap_or(px(line_h)))
                        .into_any_element();
                }
                let line = &lyrics.lines[ix];
                let at = line.at;
                let is_active = Some(ix) == active;
                let sung_now = sung_rows.iter().find(|sung| sung.at.line == ix);
                let is_lit = outgoing || sung_now.is_some_and(|sung| sung.at.lit);

                let tint = voice_tint(&voices, line.voice.as_deref());
                let tinted =
                    |color: Rgba| tint.map_or(color, |hue| palette::mix(color, hue, VOICE_TINT));
                let highlight = tint.unwrap_or_else(palette::accent);
                let sung = match self.config.line_accent {
                    true => highlight,
                    false => tinted(palette::text_bright()),
                };
                let unsung = palette::mix(sung, palette::text_muted_opaque(), word_dim);
                let with_ruby = ruby_on && !line.ruby.is_empty();
                let translation = lang
                    .and_then(|lang| line.translation(lang))
                    .filter(|translation| !translation.text.is_empty());

                let look = LineLook {
                    font,
                    wrap,
                    align,
                    style: word_style,
                    sung,
                    unsung,
                    highlight,
                };

                let backing: &[Line] = match rich && extras.backing {
                    true => &line.background,
                    false => &[],
                };
                let backed = sung_now
                    .is_some_and(|sung| sung.at.background.iter().any(|row| *row != Backing::Off));

                // Dims the line alone when only its background vocals are still being sung.
                let away = falloff(dim, dim_edge, falloff_from, ix);
                let aside = match backed && !is_lit {
                    true => away,
                    false => 1.0,
                };

                let words = sung_now
                    .and_then(|sung| sung.rows.first())
                    .map(|words| words.look(now, still, glowing))
                    .unwrap_or_default();
                let mark = match backing.is_empty() {
                    true => rest_mark,
                    false => "",
                };
                let content = line_text(line, &words, with_ruby, mark, &look);
                let content = match aside < 1.0 {
                    true => div()
                        .max_w_full()
                        .opacity(aside)
                        .child(content)
                        .into_any_element(),
                    false => content,
                };

                let mut under = tinted(match is_lit {
                    true => palette::text_muted(),
                    false => palette::text_faint(),
                });
                under.a *= aside;

                let backing_h: f32 = backing
                    .iter()
                    .map(|row| backing_height(font, ruby_on && !row.ruby.is_empty()))
                    .sum();
                let backing: Vec<AnyElement> = backing
                    .iter()
                    .enumerate()
                    .map(|(row_ix, row)| {
                        let state = sung_now
                            .and_then(|sung| sung.at.background.get(row_ix).copied())
                            .unwrap_or(Backing::Off);
                        let words = sung_now
                            .and_then(|sung| sung.rows.get(row_ix + 1))
                            .map(|words| words.look(now, still, glowing))
                            .unwrap_or_default();
                        backing_row(row, state, &words, ruby_on, &look)
                    })
                    .collect();

                let content = match with_ruby || translation.is_some() || !backing.is_empty() {
                    true => stacked(
                        content,
                        translation,
                        backing,
                        font,
                        line_h,
                        wrap,
                        align,
                        under,
                    ),
                    false => content,
                };
                let fixed_h =
                    row_height(font, line_h, with_ruby, translation.is_some()) + backing_h;

                // Browsing shows the lines ahead: they're what it's for.
                let upcoming = self.config.hide_upcoming
                    && !browsing
                    && positioned
                    && active.is_none_or(|active| ix > active);

                let opacity = if upcoming {
                    0.0
                } else if is_lit {
                    if fade_lines {
                        let fade = sung_now.map_or(1.0, |sung| sung.fade);
                        FADE_FLOOR + (1.0 - FADE_FLOOR) * fade
                    } else {
                        1.0
                    }
                } else if backed {
                    1.0
                } else {
                    away
                };

                let row = justify(
                    div()
                        .w_full()
                        .flex()
                        .flex_none()
                        .items_center()
                        .min_h(px(line_h))
                        .when(!wrap, |d| d.h(px(fixed_h)).overflow_hidden()),
                    align,
                )
                .px(tokens::SPACE_MD)
                .text_size(px(font))
                .line_height(px(line_h))
                .text_align(text_align)
                .when_some(clamp, |mut d, rows| {
                    // Not `line_clamp`: its overflow_hidden cuts the last row's descenders.
                    d.text_style()
                        .get_or_insert_with(Default::default)
                        .line_clamp = Some(rows);
                    d.text_ellipsis()
                })
                .opacity(opacity)
                .text_color(if is_lit {
                    sung
                } else {
                    tinted(palette::text_muted())
                })
                .child(content);

                let row = row.when_some(at.filter(|_| !is_active), |d, at| {
                    d.cursor_pointer()
                        // gpui's hover replaces the whole text style, so restate it or alignment and size drop.
                        .hover(move |d| {
                            d.text_color(palette::text_bright())
                                .text_size(px(font))
                                .line_height(px(line_h))
                                .text_align(text_align)
                        })
                        .on_mouse_down(
                            MouseButton::Left,
                            cx.listener(move |this, _, _, cx| {
                                this.state.player.read(cx).seek_to(at);
                                if this.browsing.is_some() {
                                    this.glide_to = Some(ix);
                                    this.browse(SEEK_SETTLE, cx);
                                }
                                cx.notify();
                            }),
                        )
                });
                let row = row.when(is_active && browsing, |d| {
                    d.on_mouse_down(
                        MouseButton::Left,
                        cx.listener(|this, _, _, cx| this.stop_browsing(cx)),
                    )
                });
                row.into_any_element()
            })
            .collect();
        self.heights = heights;

        rows
    }

    fn plain_face(&self, key: &TrackKey, lyrics: &Arc<Lyrics>, cx: &App) -> Div {
        let align = self.config.align;
        let text_align = match align {
            Align::Left => gpui::TextAlign::Left,
            Align::Center => gpui::TextAlign::Center,
            Align::Right => gpui::TextAlign::Right,
        };
        let font = self.config.font_size;
        if self.config.one_line {
            // No clock to pick a line by, so this face holds only what Title on Unsynced asks for.
            let title = self.config.show_title.then(|| self.track_name(key, cx));
            let row = div().size_full().flex();
            let row = match self.config.valign {
                VAlign::Top => row.items_start(),
                VAlign::Middle => row.items_center(),
                VAlign::Bottom => row.items_end(),
            };
            return justify(row, align)
                .px(tokens::SPACE_MD)
                .text_size(px(font))
                .text_color(palette::text_bright())
                .when_some(title, |d, title| {
                    d.child(div().max_w_full().truncate().child(title))
                });
        }

        let spacing = self.config.line_spacing;
        let body = div()
            .flex()
            .flex_col()
            .w_full()
            .p(tokens::SPACE_MD)
            .text_size(px(font))
            .line_height(px(font * spacing))
            .text_color(palette::text())
            .children(lyrics.lines.iter().map(|line| {
                if line.text.is_empty() && line.background.is_empty() {
                    div().h(px(font * spacing * 0.5))
                } else {
                    div()
                        .w_full()
                        .text_align(text_align)
                        .child(SharedString::from(line.text.clone()))
                        .children(line.background.iter().map(|row| {
                            div()
                                .text_size(px(font * BACKING_SIZE))
                                .text_color(palette::text_muted())
                                .child(SharedString::from(row.text.clone()))
                        }))
                }
            }));
        let title = self.config.show_title.then(|| self.track_name(key, cx));
        div()
            .size_full()
            .flex()
            .flex_col()
            .when_some(title, |d, title| {
                d.child(
                    div()
                        .flex_none()
                        .w_full()
                        .px(tokens::SPACE_MD)
                        .pt(tokens::SPACE_MD)
                        .pb(tokens::SPACE_SM)
                        .text_size(px(font))
                        .text_align(text_align)
                        .text_color(palette::text_bright())
                        .truncate()
                        .child(title),
                )
            })
            .child(
                div()
                    .id("lyrics-sheet")
                    .flex_1()
                    .min_h_0()
                    .w_full()
                    .overflow_y_scroll()
                    .track_scroll(&self.text_scroll)
                    .child(
                        div()
                            .min_h_full()
                            .w_full()
                            .flex()
                            .flex_col()
                            .justify_center()
                            .child(body),
                    ),
            )
            .child(panel::scroll_fades(&self.text_scroll, Axis::Vertical))
    }
}

/// One row's words as they're drawn: how far the head has come and when each piece rose.
#[derive(Clone, Default)]
struct Words {
    head: Option<usize>,
    risen: Vec<Option<Instant>>,
}

impl Words {
    fn track_rise(&mut self, row: &Line, build: bool, ruby: bool, lasting: f32) -> bool {
        let Some(head) = self.head.filter(|_| build) else {
            self.risen.clear();
            return false;
        };

        let pieces = rise_pieces(row, ruby);
        if self.risen.len() != pieces.len() {
            self.risen = vec![None; pieces.len()];
        }

        stamp_rise(&mut self.risen, &pieces, head, Instant::now(), lasting)
    }

    fn look(&self, now: Instant, still: bool, glowing: bool) -> WordsLook {
        WordsLook {
            head: self.head,
            lifts: self.risen.iter().map(|at| lift(*at, now, still)).collect(),
            glows: match glowing {
                true => self.risen.iter().map(|at| glow(*at, now)).collect(),
                false => Vec::new(),
            },
        }
    }
}

#[derive(Default)]
struct WordsLook {
    head: Option<usize>,
    lifts: Vec<f32>,
    glows: Vec<f32>,
}

/// A line being sung as it's drawn. `rows` is the line's own words, then each background row's.
#[derive(Clone, Default)]
struct Sung {
    at: Singing,
    fade: f32,
    rows: Vec<Words>,
}

impl Sung {
    fn heads(&self) -> impl Iterator<Item = Option<usize>> {
        self.rows.iter().map(|words| words.head)
    }
}

fn falloff(dim: f32, edge: DimEdge, active: Option<usize>, ix: usize) -> f32 {
    let Some(active) = active else {
        return 1.0;
    };
    if !edge.dims(ix < active) {
        return 1.0;
    }
    curve::falloff(dim, ix.abs_diff(active) as u32)
}

/// The line `at` falls on, down a sheet of these row heights under `pad`.
fn middle_line(heights: &[Pixels], pad: Pixels, at: Pixels) -> Option<usize> {
    let mut bottom = pad;
    heights
        .iter()
        .position(|height| {
            bottom += *height;
            bottom > at
        })
        .or(heights.len().checked_sub(1))
}

// A line wrapped taller than the panel ends in an ellipsis rather than in cut glyphs.
fn fitting_rows(height: Pixels, line_h: f32) -> Option<usize> {
    (height > px(0.)).then(|| ((f32::from(height) / line_h).floor() as usize).max(1))
}

/// One Line at a Time's change of line: the line shown, the one leaving and when it began.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
struct Turn {
    shown: Option<usize>,
    from: Option<usize>,
    at: Option<Instant>,
}

impl Turn {
    /// Moves to `next`. Under Reduce Motion the change is a cut.
    fn show(&mut self, next: Option<usize>, now: Instant, still: bool) {
        if next == self.shown {
            return;
        }

        self.from = if still { None } else { self.shown };
        self.at = (!still).then_some(now);
        self.shown = next;
    }

    /// How far the change has come, or None once it has landed.
    fn progress(&mut self, now: Instant) -> Option<f32> {
        let at = self.at?;
        let p = glide(now.saturating_duration_since(at).as_secs_f32());
        if p >= 1.0 {
            self.at = None;
            self.from = None;
            return None;
        }

        Some(p)
    }
}

/// `glide_step_axis` as a curve over time: each frame covers the same share of what's left, so
/// after `elapsed` seconds `0.08^(10 * elapsed)` remains. It lands where the list would snap.
fn glide(elapsed: f32) -> f32 {
    let left = 0.08_f32.powf(elapsed.max(0.0) * 10.0);
    if left < GLIDE_LANDED { 1.0 } else { 1.0 - left }
}

fn one_line_shown(active: Option<usize>, positioned: bool, count: usize) -> Option<usize> {
    match active {
        Some(ix) => Some(ix),
        None if !positioned && count > 0 => Some(0),
        None => None,
    }
}

fn text_align(align: Align) -> gpui::TextAlign {
    match align {
        Align::Left => gpui::TextAlign::Left,
        Align::Center => gpui::TextAlign::Center,
        Align::Right => gpui::TextAlign::Right,
    }
}

fn word_spans(text: &str) -> Vec<Range<usize>> {
    let mut spans = Vec::new();
    let mut open: Option<usize> = None;
    for (ix, ch) in text.char_indices() {
        match (ch.is_whitespace(), open) {
            (false, None) => open = Some(ix),
            (true, Some(from)) => {
                spans.push(from..ix);
                open = None;
            }
            _ => {}
        }
    }
    if let Some(from) = open {
        spans.push(from..text.len());
    }
    spans
}

fn word_pieces(text: &str, words: &[lyrics::Word]) -> Vec<Vec<Range<usize>>> {
    let mut cuts: Vec<usize> = words
        .iter()
        .flat_map(|word| [word.range.start, word.range.end])
        .collect();
    cuts.sort_unstable();
    cuts.dedup();

    word_spans(text)
        .into_iter()
        .map(|span| {
            let mut pieces = Vec::new();
            let mut from = span.start;
            for &cut in cuts
                .iter()
                .filter(|&&cut| cut > span.start && cut < span.end)
            {
                pieces.push(from..cut);
                from = cut;
            }
            pieces.push(from..span.end);
            pieces
        })
        .collect()
}

/// The pieces Build raises one by one: a line's runs when it shows readings, else its words
/// cut at their syllable stamps.
fn rise_pieces(line: &Line, ruby: bool) -> Vec<Range<usize>> {
    if ruby && !line.ruby.is_empty() {
        return ruby_runs(&line.text, &line.ruby)
            .into_iter()
            .map(|(range, _)| range)
            .collect();
    }

    word_pieces(&line.text, &line.words)
        .into_iter()
        .flatten()
        .collect()
}

/// Scripts that break between any two characters, so each character wraps on its own.
fn breaks_anywhere(c: char) -> bool {
    matches!(c, '\u{3000}'..='\u{30ff}' | '\u{3400}'..='\u{9fff}' | '\u{ff00}'..='\u{ffef}')
}

/// How a line with readings wraps: each reading's base whole, the rest a piece per word, or
/// per character where the script breaks anywhere. A space stays with the word before it.
/// The index is the reading a piece carries.
fn ruby_runs(text: &str, ruby: &[lyrics::Ruby]) -> Vec<(Range<usize>, Option<usize>)> {
    let mut cuts = vec![0, text.len()];
    let mut after_space = false;
    for (at, c) in text.char_indices() {
        if breaks_anywhere(c) {
            cuts.extend([at, at + c.len_utf8()]);
        }
        if after_space && !c.is_whitespace() {
            cuts.push(at);
        }
        after_space = c.is_whitespace();
    }
    cuts.extend(ruby.iter().flat_map(|r| [r.range.start, r.range.end]));

    cuts.retain(|cut| {
        !ruby
            .iter()
            .any(|r| r.range.start < *cut && *cut < r.range.end)
    });
    cuts.sort_unstable();
    cuts.dedup();

    cuts.windows(2)
        .map(|pair| {
            let range = pair[0]..pair[1];
            let reading = ruby.iter().position(|r| r.range == range);
            (range, reading)
        })
        .collect()
}

struct LineLook {
    font: f32,
    wrap: bool,
    align: Align,
    style: WordStyle,
    sung: Rgba,
    unsung: Rgba,

    /// What a word lights up in as it's sung: the voice's own hue, or the accent.
    highlight: Rgba,
}

/// A row's words, with the head running through them when it follows the row.
fn line_text(
    line: &Line,
    words: &WordsLook,
    with_ruby: bool,
    mark: &'static str,
    look: &LineLook,
) -> AnyElement {
    if with_ruby {
        return ruby_line(line, words, look);
    }

    let text = &line.text;
    match (words.head.filter(|_| !text.is_empty()), look.style) {
        // Bare in the flex row the text takes its unwrapped width and runs past the panel.
        (Some(head), WordStyle::Fill) => div()
            .max_w_full()
            .when(!look.wrap, |d| d.truncate())
            .child(gpui::StyledText::new(text.clone()).with_highlights([(
                head..text.len(),
                gpui::HighlightStyle {
                    color: Some(look.unsung.into()),
                    ..Default::default()
                },
            )]))
            .into_any_element(),

        (Some(_), WordStyle::Build) => {
            let rise = look.font * WORD_RISE;
            // The words are flex items, so text_align can't reach them. Justify aligns each line.
            justify(div().max_w_full().flex().flex_row().flex_wrap(), look.align)
                .children({
                    let (lifts, glows) = (&words.lifts, &words.glows);
                    let mut p = 0;
                    let spans = word_pieces(text, &line.words);
                    let final_word = spans.len().saturating_sub(1);
                    spans.into_iter().enumerate().map(move |(w, pieces)| {
                        let last = pieces.len() - 1;
                        let row: Vec<_> = pieces
                            .into_iter()
                            .enumerate()
                            .map(|(ix, piece)| {
                                let opacity = lifts.get(p).copied().unwrap_or(1.0);
                                let color = word_color(glows, p, look);
                                p += 1;

                                let gap = if ix == last && w != final_word {
                                    "\u{a0}"
                                } else {
                                    ""
                                };
                                div()
                                    .relative()
                                    .top(px((1.0 - opacity) * rise))
                                    .opacity(opacity)
                                    .when_some(color, |d, color| d.text_color(color))
                                    .child(SharedString::from(format!("{}{gap}", &text[piece])))
                            })
                            .collect();
                        div().flex().flex_row().children(row)
                    })
                })
                .into_any_element()
        }

        _ => div()
            .max_w_full()
            .when(!look.wrap, |d| d.truncate())
            .child(if text.is_empty() {
                SharedString::from(mark)
            } else {
                SharedString::from(text.clone())
            })
            .into_any_element(),
    }
}

/// A background row under its line, smaller, and lit by its own times.
fn backing_row(
    row: &Line,
    state: Backing,
    words: &WordsLook,
    ruby_on: bool,
    look: &LineLook,
) -> AnyElement {
    let look = LineLook {
        font: look.font * BACKING_SIZE,
        ..*look
    };

    // The head paints what it hasn't reached yet itself.
    let color = match state {
        Backing::Off => None,
        Backing::Waiting if words.head.is_none() => Some(look.unsung),
        Backing::Waiting | Backing::Sung => Some(look.sung),
    };

    div()
        .max_w_full()
        .text_size(px(look.font))
        .line_height(px(look.font * BACKING_SPACING))
        .when_some(color, |d, color| d.text_color(color))
        .child(line_text(
            row,
            words,
            ruby_on && !row.ruby.is_empty(),
            "",
            &look,
        ))
        .into_any_element()
}

/// Every piece keeps a reading row, empty or not, so the bases share a baseline however the
/// line wraps.
fn ruby_line(line: &Line, words: &WordsLook, look: &LineLook) -> AnyElement {
    let (head, style) = (words.head, look.style);
    let reading_h = look.font * RUBY_ROW;
    let base_h = look.font * STACK_LINE;
    let rise = look.font * WORD_RISE;
    let text = &line.text;
    let shown = |part: &str| part.replace(' ', "\u{a0}");

    let pieces = ruby_runs(text, &line.ruby)
        .into_iter()
        .enumerate()
        .map(|(ix, (range, ruby))| {
            let piece = shown(&text[range.clone()]);
            let reading = ruby
                .map(|r| line.ruby[r].reading.clone())
                .unwrap_or_default();

            // Fill dims what the head hasn't reached; Build hides it until it rises.
            let filling = style == WordStyle::Fill && head.is_some();
            let reached = head.map_or(range.len(), |head| {
                head.saturating_sub(range.start).min(range.len())
            });
            let base = if filling && reached > 0 && reached < range.len() {
                let cut = shown(&text[range.start..range.start + reached]).len();
                let len = piece.len();
                gpui::StyledText::new(piece)
                    .with_highlights([(
                        cut..len,
                        gpui::HighlightStyle {
                            color: Some(look.unsung.into()),
                            ..Default::default()
                        },
                    )])
                    .into_any_element()
            } else {
                SharedString::from(piece).into_any_element()
            };

            let column = div()
                .flex()
                .flex_col()
                .items_center()
                .when(filling && reached == 0, |d| d.text_color(look.unsung))
                .child(
                    div()
                        .h(px(reading_h))
                        .text_size(px(look.font * RUBY_SIZE))
                        .line_height(px(reading_h))
                        .whitespace_nowrap()
                        .child(SharedString::from(reading)),
                )
                .child(
                    div()
                        .line_height(px(base_h))
                        .whitespace_nowrap()
                        .child(base),
                );

            match (head, style) {
                (Some(_), WordStyle::Build) => {
                    let opacity = words.lifts.get(ix).copied().unwrap_or(1.0);
                    column
                        .relative()
                        .top(px((1.0 - opacity) * rise))
                        .opacity(opacity)
                        .when_some(word_color(&words.glows, ix, look), |d, color| {
                            d.text_color(color)
                        })
                }
                _ => column,
            }
        });

    justify(div().max_w_full().flex().flex_row().items_end(), look.align)
        .map(|d| {
            if look.wrap {
                d.flex_wrap()
            } else {
                d.overflow_hidden()
            }
        })
        .children(pieces)
        .into_any_element()
}

/// The padding above and below a stacked line, which together with its tight text make up
/// one line height.
fn stack_pad(font: f32, line_h: f32) -> f32 {
    ((line_h - font * STACK_LINE) / 2.0).max(0.0)
}

#[allow(clippy::too_many_arguments)]
fn stacked(
    content: AnyElement,
    translation: Option<&lyrics::Translation>,
    backing: Vec<AnyElement>,
    font: f32,
    line_h: f32,
    wrap: bool,
    align: Align,
    color: Rgba,
) -> AnyElement {
    let column = items(div().max_w_full().flex().flex_col(), align)
        .py(px(stack_pad(font, line_h)))
        .line_height(px(font * STACK_LINE))
        .child(content);
    let size = font * TRANSLATION_SIZE;

    column
        .when_some(translation, |d, translation| {
            d.child(
                div()
                    .max_w_full()
                    .text_size(px(size))
                    .line_height(px(size * TRANSLATION_SPACING))
                    .text_color(color)
                    .when(!wrap, |d| d.truncate())
                    .child(SharedString::from(translation.text.clone())),
            )
        })
        .children(backing)
        .into_any_element()
}

/// What a background row adds under its line.
fn backing_height(font: f32, ruby: bool) -> f32 {
    let spacing = match ruby {
        true => RUBY_ROW + STACK_LINE,
        false => BACKING_SPACING,
    };

    font * BACKING_SIZE * spacing
}

/// A row's height with Wrap Lines off, where it can't grow to fit what it holds. A stacked
/// line's pads and tight text come to one line height, and the reading and translation rows
/// add to it.
fn row_height(font: f32, line_h: f32, ruby: bool, translation: bool) -> f32 {
    let reading = match ruby {
        true => font * RUBY_ROW,
        false => 0.0,
    };
    let under = match translation {
        true => font * TRANSLATION_SIZE * TRANSLATION_SPACING,
        false => 0.0,
    };

    line_h.max(font * STACK_LINE) + reading + under
}

/// What a line shows besides its words.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
struct Extras {
    ruby: bool,
    translation: bool,
    backing: bool,
}

/// Whether readings, translations and background vocals each fit a panel this tall. Before the
/// first layout there's no height to go on, so all of them show.
fn extras_fit(room: f32, font: f32, spacing: f32) -> Extras {
    let line_h = line_height(font, spacing);
    let fits = |height: f32| room <= 0.0 || height <= room;

    Extras {
        ruby: fits(row_height(font, line_h, true, false)),
        translation: fits(row_height(font, line_h, false, true)),
        backing: fits(row_height(font, line_h, false, false) + backing_height(font, false)),
    }
}

/// The translation a sheet shows: the one picked when it carries it, else its first.
fn shown_language<'a>(languages: &'a [String], picked: Option<&str>) -> Option<&'a str> {
    languages
        .iter()
        .find(|lang| Some(lang.as_str()) == picked)
        .or(languages.first())
        .map(String::as_str)
}

/// The sheet's voice labels in the order they first sing.
fn voice_order(lyrics: &Lyrics) -> Vec<&str> {
    let mut order: Vec<&str> = Vec::new();
    for voice in lyrics.lines.iter().filter_map(|line| line.voice.as_deref()) {
        if !order.contains(&voice) {
            order.push(voice);
        }
    }
    order
}

/// A voice's hue: the accent turned a golden angle per voice, so neighbours stay apart. One
/// voice alone has nothing to stand apart from.
fn voice_tint(voices: &[&str], voice: Option<&str>) -> Option<Rgba> {
    if voices.len() < 2 {
        return None;
    }

    let ix = voices.iter().position(|v| Some(*v) == voice)?;
    let (l, c, h) = palette::rgba_to_oklch(palette::accent());
    let golden = std::f32::consts::TAU * 0.381_966;

    Some(palette::oklch_to_rgba(
        l,
        c.max(0.08),
        h + ix as f32 * golden,
        1.0,
    ))
}

fn translation_flyout(
    menu: PopupMenu,
    languages: Vec<String>,
    panel: &gpui::Entity<LyricsPanel>,
    window: &mut Window,
    cx: &mut App,
) -> PopupMenu {
    let panel = panel.clone();
    let submenu = PopupMenu::build(window, cx, move |mut submenu, _, cx| {
        panel::follow_panel(&panel, cx);
        submenu = submenu.check_side(Side::Right).item(panel::check_row(
            rox_i18n::t!("shader-pick-none"),
            None,
            |this: &LyricsPanel| !this.config.translations,
            |this, cx| {
                this.config.translations = false;
                cx.notify();
            },
            &panel,
        ));

        for lang in &languages {
            let all = languages.clone();
            let (shown, picked) = (lang.clone(), lang.clone());
            submenu = submenu.item(panel::check_row(
                lang.clone(),
                None,
                move |this: &LyricsPanel| {
                    let current = this.config.translation.as_deref();
                    this.config.translations && shown_language(&all, current) == Some(&shown)
                },
                move |this: &mut LyricsPanel, cx: &mut Context<LyricsPanel>| {
                    this.config.translations = true;
                    this.config.translation = Some(picked.clone());
                    cx.notify();
                },
                &panel,
            ));
        }
        submenu
    });

    menu.item(PopupMenuItem::submenu(
        rox_i18n::t!("lyrics-translation"),
        submenu,
    ))
}

fn stamp_rise(
    risen: &mut [Option<Instant>],
    spans: &[Range<usize>],
    head: usize,
    now: Instant,
    lasting: f32,
) -> bool {
    let mut moving = false;
    for (span, at) in spans.iter().zip(risen.iter_mut()) {
        if head <= span.start {
            *at = None;
            continue;
        }

        let since = *at.get_or_insert(now);
        moving |= now.duration_since(since).as_secs_f32() < lasting;
    }
    moving
}

fn lift(at: Option<Instant>, now: Instant, still: bool) -> f32 {
    match at {
        None => 0.0,
        Some(_) if still => 1.0,
        Some(at) => rise(now.duration_since(at).as_secs_f32()),
    }
}

fn rise(elapsed: f32) -> f32 {
    let t = (elapsed / WORD_RISE_SECS).clamp(0.0, 1.0);
    1.0 - (1.0 - t).powi(3)
}

/// How much of the accent a word still shows: all of it while it rises, then easing away.
fn glow(at: Option<Instant>, now: Instant) -> f32 {
    let Some(at) = at else {
        return 1.0;
    };

    let settling = now.duration_since(at).as_secs_f32() - WORD_RISE_SECS;
    let t = (settling / WORD_SETTLE_SECS).clamp(0.0, 1.0);
    1.0 - t * t * (3.0 - 2.0 * t)
}

/// None where a word has settled, which leaves it the line's color.
fn word_color(glows: &[f32], ix: usize, look: &LineLook) -> Option<Rgba> {
    let glow = glows.get(ix).copied().filter(|glow| *glow > 0.0)?;

    Some(palette::mix(look.sung, look.highlight, glow))
}

fn sheet(text: String) -> Lyrics {
    Lyrics::from_text(text, lyrics::Source::Tag)
}

fn placeholder(text: impl Into<SharedString>) -> Div {
    div()
        .size_full()
        .flex()
        .items_center()
        .justify_center()
        .p(tokens::SPACE_MD)
        .text_color(palette::text_faint())
        .child(text.into())
}

fn loading() -> Div {
    div()
        .size_full()
        .flex()
        .items_center()
        .justify_center()
        .p(tokens::SPACE_MD)
        .text_color(palette::text_faint())
        .child(Spinner::new().with_size(gpui_component::Size::Small))
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::Duration;

    fn lit(line: usize) -> Singing {
        Singing {
            line,
            lit: true,
            background: Vec::new(),
        }
    }

    #[test]
    fn a_panel_that_never_draws_asks_once_per_change() {
        let line = |ix| Some((None, vec![lit(ix)], vec![None]));
        let (mut asked, mut drawn) = (None, false);

        assert!(ask_once(&mut asked, &mut drawn, line(1)));
        assert!(
            !ask_once(&mut asked, &mut drawn, line(1)),
            "the same line again"
        );
        assert!(ask_once(&mut asked, &mut drawn, line(2)));
        assert!(
            !ask_once(&mut asked, &mut drawn, None),
            "drawn and up to date"
        );
        assert!(ask_once(&mut asked, &mut drawn, line(2)), "behind again");
    }

    #[test]
    fn a_hidden_panel_asks_once_per_line_not_per_character() {
        let at = |line, head| Some((None, vec![lit(line)], vec![Some(head)]));
        let (mut asked, mut drawn) = (None, false);

        assert!(ask_once(&mut asked, &mut drawn, at(1, 0)));
        assert!(!ask_once(&mut asked, &mut drawn, at(1, 1)));
        assert!(ask_once(&mut asked, &mut drawn, at(2, 0)));

        drawn = true;
        assert!(ask_once(&mut asked, &mut drawn, at(2, 1)));
    }

    #[test]
    fn follow_words_reads_the_switch_a_saved_panel_has() {
        for (dump, follow) in [
            (serde_json::json!(false), FollowWords::Off),
            (serde_json::json!("synced"), FollowWords::Synced),
            (serde_json::json!(true), FollowWords::Always),
        ] {
            let read: FollowWords = serde_json::from_value(dump.clone()).unwrap();

            assert_eq!(read, follow);
            assert_eq!(serde_json::to_value(read).unwrap(), dump);
        }

        let bare: LyricsConfig = serde_json::from_str("{}").unwrap();
        assert_eq!(bare.word_by_word, FollowWords::Synced);
    }

    #[test]
    fn synced_follows_only_a_line_with_word_times() {
        let (lines, _) = lyrics::parse("[00:01.00]<00:01.00>one <00:02.00>two\n[00:03.00]plain\n");
        let follows = |follow: FollowWords| [follow.follows(&lines[0]), follow.follows(&lines[1])];

        assert_eq!(follows(FollowWords::Off), [false, false]);
        assert_eq!(follows(FollowWords::Synced), [true, false]);
        assert_eq!(follows(FollowWords::Always), [true, true]);
    }

    #[test]
    fn builtin_presets_round_trip_through_the_dump() {
        for (key, config) in builtin_presets() {
            let info = rox_dock::PanelInfo::panel(serde_json::to_value(&config).unwrap());
            let back: LyricsConfig = panel::config_from_info(&info);

            assert_eq!(back.word_by_word, config.word_by_word, "{key}");
            assert!(back.word_style == config.word_style, "{key}");
            assert_eq!(back.hide_upcoming, config.hide_upcoming, "{key}");
            assert_eq!(back.fade_lines, config.fade_lines, "{key}");
            assert_eq!(back.bold, config.bold, "{key}");
            assert_eq!(back.font_size, config.font_size, "{key}");
            assert_eq!(back.line_spacing, config.line_spacing, "{key}");
            assert_eq!(back.dim, config.dim, "{key}");
            assert!(back.dim_edge == config.dim_edge, "{key}");
            assert!(back.rest_mark == config.rest_mark, "{key}");
            assert_eq!(back.search_button, config.search_button, "{key}");
            assert!(back.chrome.title.is_none(), "{key}");
        }
    }

    #[test]
    fn one_line_starts_off_and_round_trips() {
        let config = LyricsConfig::default();
        assert!(!config.one_line);

        let on = LyricsConfig {
            one_line: true,
            ..config
        };
        let info = rox_dock::PanelInfo::panel(serde_json::to_value(&on).unwrap());
        let back: LyricsConfig = panel::config_from_info(&info);
        assert!(back.one_line);

        let old = rox_dock::PanelInfo::panel(serde_json::json!({ "bold": true }));
        let back: LyricsConfig = panel::config_from_info(&old);
        assert!(back.bold && !back.one_line);
        assert!(
            back.valign == VAlign::Middle,
            "a saved panel keeps its centred line"
        );

        let low =
            rox_dock::PanelInfo::panel(serde_json::json!({ "one_line": true, "valign": "bottom" }));
        let back: LyricsConfig = panel::config_from_info(&low);
        assert!(back.valign == VAlign::Bottom);
    }

    #[test]
    fn a_new_panel_browses_and_one_saved_without_the_wheel_seeks() {
        assert_eq!(LyricsConfig::default().wheel, WheelAction::Browse);

        let saved: LyricsConfig =
            serde_json::from_value(serde_json::json!({ "follow": true })).unwrap();
        assert_eq!(saved.wheel, WheelAction::Seek);

        for wheel in [WheelAction::Browse, WheelAction::Seek] {
            let dump = serde_json::to_value(LyricsConfig {
                wheel,
                ..LyricsConfig::default()
            })
            .unwrap();
            let read: LyricsConfig = serde_json::from_value(dump).unwrap();
            assert_eq!(read.wheel, wheel);
        }
    }

    #[test]
    fn the_middle_line_is_the_one_under_the_point() {
        let heights = [px(20.), px(40.), px(20.)];
        let at = |y: f32| middle_line(&heights, px(100.), px(y));

        assert_eq!(at(0.), Some(0));
        assert_eq!(at(119.), Some(0));
        assert_eq!(at(120.), Some(1));
        assert_eq!(at(165.), Some(2));
        assert_eq!(at(500.), Some(2));
        assert_eq!(middle_line(&[], px(100.), px(0.)), None);
    }

    #[test]
    fn the_search_button_starts_off_and_a_saved_choice_survives() {
        assert!(!LyricsConfig::default().search_button);

        let saved = rox_dock::PanelInfo::panel(serde_json::json!({ "search_button": true }));
        let back: LyricsConfig = panel::config_from_info(&saved);
        assert!(back.search_button);

        let unset = rox_dock::PanelInfo::panel(serde_json::json!({ "bold": true }));
        let back: LyricsConfig = panel::config_from_info(&unset);
        assert!(!back.search_button);
    }

    #[test]
    fn a_saved_text_shadow_key_is_ignored() {
        let old = rox_dock::PanelInfo::panel(
            serde_json::json!({ "text_shadow": true, "bold": true, "one_line": true }),
        );
        let back: LyricsConfig = panel::config_from_info(&old);
        assert!(back.bold && back.one_line, "the rest still loads");

        let saved = serde_json::to_value(&back).unwrap();
        assert!(saved.get("text_shadow").is_none());
    }

    #[test]
    fn a_saved_auto_search_key_is_ignored() {
        let mut dump = serde_json::to_value(LyricsConfig {
            search_button: true,
            ..LyricsConfig::default()
        })
        .expect("dumps");
        dump["auto_search"] = true.into();

        let read: LyricsConfig = serde_json::from_value(dump).expect("reads");
        assert!(read.search_button);

        let saved = serde_json::to_value(&read).expect("dumps");
        assert!(saved.get("auto_search").is_none());
    }

    #[test]
    fn an_unsure_lookup_offers_its_matches_with_the_search_button_off() {
        assert_eq!(Offer::of(false, Some(3), false), Some(Offer::Pick(3)));
        assert_eq!(Offer::of(false, Some(3), true), Some(Offer::Pick(3)));

        assert_eq!(Offer::of(false, None, false), None);
        assert_eq!(Offer::of(false, None, true), Some(Offer::Search));

        assert_eq!(Offer::of(true, Some(3), true), Some(Offer::LookAgain));
        assert_eq!(Offer::of(true, Some(3), false), None);
    }

    #[test]
    fn build_words_appear_in_place_under_reduce_motion() {
        let now = Instant::now();
        assert_eq!(lift(None, now, true), 0.0, "an unsung word stays hidden");
        assert_eq!(lift(Some(now), now, true), 1.0, "a sung word lands at once");
        assert_eq!(
            lift(Some(now), now, false),
            0.0,
            "and rises from the start without it"
        );

        let spans = word_spans("slow sung line");
        let mut risen = vec![None; spans.len()];
        assert!(
            stamp_rise(&mut risen, &spans, 1, now, WORD_RISE_SECS),
            "still moving with motion on"
        );
    }

    #[test]
    fn a_one_line_turn_rises_the_new_line_in_and_lets_the_last_go() {
        let start = Instant::now();
        let mut turn = Turn::default();

        turn.show(Some(0), start, false);
        assert_eq!(
            (turn.shown, turn.from),
            (Some(0), None),
            "the first line rises from nothing"
        );
        assert_eq!(turn.progress(start), Some(0.0));

        let landed = start + Duration::from_millis(400);
        assert_eq!(turn.progress(landed), None);
        assert_eq!(turn.from, None);

        turn.show(Some(1), landed, false);
        assert_eq!((turn.shown, turn.from), (Some(1), Some(0)));

        let mut last = 0.0;
        for ms in [16, 33, 50, 83, 116] {
            let p = turn
                .progress(landed + Duration::from_millis(ms))
                .expect("still turning");
            assert!(p > last && p < 1.0, "{ms} ms: {p}");
            last = p;
        }
        assert_eq!(turn.progress(landed + Duration::from_millis(400)), None);

        turn.show(Some(1), landed, false);
        assert_eq!(turn.at, None, "the same line again is no turn");
    }

    #[test]
    fn a_one_line_turn_cuts_under_reduce_motion() {
        let now = Instant::now();
        let mut turn = Turn::default();

        turn.show(Some(0), now, true);
        turn.show(Some(1), now, true);
        assert_eq!((turn.shown, turn.from), (Some(1), None));
        assert_eq!(turn.progress(now), None);
    }

    #[test]
    fn a_one_line_turn_lands_where_the_list_glide_snaps() {
        assert_eq!(glide(0.0), 0.0);
        assert_eq!(glide(1.0), 1.0);

        // The list's glide, stepped at 60 fps, against the curve at the same moment.
        let mut left = 1.0_f32;
        for frame in 1..=6 {
            left *= 0.08_f32.powf(10.0 / 60.0);
            let t = frame as f32 / 60.0;
            assert!((glide(t) - (1.0 - left)).abs() < 1e-4, "frame {frame}");
        }
    }

    #[test]
    fn one_line_shows_the_active_line_or_the_first_with_no_clock() {
        assert_eq!(one_line_shown(Some(3), true, 10), Some(3));
        assert_eq!(one_line_shown(Some(3), false, 10), Some(3));
        assert_eq!(
            one_line_shown(None, true, 10),
            None,
            "before the first line"
        );
        assert_eq!(one_line_shown(None, false, 10), Some(0));
        assert_eq!(one_line_shown(None, false, 0), None);
    }

    #[test]
    fn a_short_panel_clamps_to_the_rows_it_holds() {
        assert_eq!(fitting_rows(px(0.), 26.4), None, "not measured yet");
        assert_eq!(fitting_rows(px(20.), 26.4), Some(1));
        assert_eq!(fitting_rows(px(64.), 26.4), Some(2));
        assert_eq!(fitting_rows(px(80.), 26.4), Some(3));
    }

    #[test]
    fn rise_eases_from_zero_to_one_and_holds() {
        assert_eq!(rise(0.0), 0.0);
        assert_eq!(rise(WORD_RISE_SECS), 1.0);
        assert_eq!(rise(WORD_RISE_SECS * 4.0), 1.0);

        let frame = 1.0 / 60.0;
        let mut last = 0.0;
        let mut t = 0.0;
        while t <= WORD_RISE_SECS {
            let now = rise(t);
            assert!(now >= last);
            assert!(now - last <= 3.0 * frame / WORD_RISE_SECS + 1e-4);
            last = now;
            t += frame;
        }
    }

    #[test]
    fn a_word_rises_on_the_clock_not_the_head() {
        let spans = word_spans("slow sung line");
        let mut risen = vec![None; spans.len()];
        let start = Instant::now();

        assert!(stamp_rise(&mut risen, &spans, 1, start, WORD_RISE_SECS));
        assert_eq!(risen[0], Some(start));
        assert!(risen[1..].iter().all(Option::is_none));

        let later = start + std::time::Duration::from_secs_f32(WORD_RISE_SECS * 2.0);
        assert!(!stamp_rise(&mut risen, &spans, 1, later, WORD_RISE_SECS));
        assert_eq!(risen[0], Some(start));

        assert!(stamp_rise(&mut risen, &spans, 6, later, WORD_RISE_SECS));
        assert_eq!(risen[1], Some(later));
        assert!(!stamp_rise(&mut risen, &spans, 0, later, WORD_RISE_SECS));
        assert!(risen.iter().all(Option::is_none));
    }

    #[test]
    fn each_sung_row_builds_its_own_words() {
        let (lines, _) = lyrics::parse(
            "[00:01.00]<00:01.00>one <00:02.00>two<00:05.00>\n[bg:<00:03.00>ooh <00:04.00>ahh<00:06.00>]\n",
        );
        let (line, row) = (&lines[0], &lines[0].background[0]);
        let mut words = [Words::default(), Words::default()];
        words[0].head = Some(lyrics::read_head(line, 3.5, None));
        words[1].head = Some(lyrics::read_head(row, 3.5, None));

        assert!(words[0].track_rise(line, true, false, WORD_RISE_SECS));
        assert!(words[1].track_rise(row, true, false, WORD_RISE_SECS));
        let risen =
            |words: &Words| -> Vec<bool> { words.risen.iter().map(Option::is_some).collect() };
        assert_eq!(risen(&words[0]), [true, true]);
        assert_eq!(risen(&words[1]), [true, false]);

        // Fill keeps no words waiting to rise.
        assert!(!words[1].track_rise(row, false, false, WORD_RISE_SECS));
        assert!(words[1].risen.is_empty());
    }

    fn pieces_of(sheet: &str) -> (String, Vec<Vec<String>>) {
        let (lines, _) = lyrics::parse(sheet);
        let line = &lines[0];
        let pieces = word_pieces(&line.text, &line.words)
            .into_iter()
            .map(|word| {
                word.into_iter()
                    .map(|piece| line.text[piece].to_string())
                    .collect()
            })
            .collect();
        (line.text.clone(), pieces)
    }

    #[test]
    fn build_splits_a_word_at_its_syllable_stamps() {
        let (text, pieces) =
            pieces_of("[00:12.00]<00:12.00>Hel<00:12.30>lo <00:12.60>wor<00:12.90>ld<00:13.50>\n");
        assert_eq!(text, "Hello world");
        assert_eq!(pieces, [vec!["Hel", "lo"], vec!["wor", "ld"]]);

        let (lines, _) = lyrics::parse(
            "[00:12.00]<00:12.00>Hel<00:12.30>lo <00:12.60>wor<00:12.90>ld<00:13.50>\n",
        );
        let flat: Vec<Range<usize>> = word_pieces(&lines[0].text, &lines[0].words)
            .into_iter()
            .flatten()
            .collect();
        let mut risen = vec![None; flat.len()];
        assert!(stamp_rise(
            &mut risen,
            &flat,
            3,
            Instant::now(),
            WORD_RISE_SECS
        ));
        assert!(risen[0].is_some());
        assert!(risen[1..].iter().all(Option::is_none));
    }

    #[test]
    fn build_keeps_whole_words_for_word_stamps_and_plain_lines() {
        let (_, pieces) = pieces_of(
            "[00:12.00]<00:12.00>Bring <00:12.40>me <00:12.80>to <00:13.10>life<00:15.00>\n",
        );
        assert_eq!(
            pieces,
            [vec!["Bring"], vec!["me"], vec!["to"], vec!["life"]]
        );

        let (_, pieces) = pieces_of("[00:12.00]<00:12.00>two words <00:13.00>more\n");
        assert_eq!(pieces, [vec!["two"], vec!["words"], vec!["more"]]);

        let (_, pieces) = pieces_of("[00:12.00]line synced\n");
        assert_eq!(pieces, [vec!["line"], vec!["synced"]]);
    }

    #[test]
    fn xlrc_options_start_on_and_a_saved_language_survives() {
        let config = LyricsConfig::default();
        assert!(config.furigana && config.translations && config.voice_colours);
        assert_eq!(config.translation, None);
        assert!(
            serde_json::to_value(&config)
                .unwrap()
                .get("translation")
                .is_none()
        );

        let old = rox_dock::PanelInfo::panel(serde_json::json!({ "one_line": true }));
        let back: LyricsConfig = panel::config_from_info(&old);
        assert!(back.furigana && back.translations && back.voice_colours);

        let picked = LyricsConfig {
            translations: false,
            translation: Some("ja-Latn".into()),
            ..LyricsConfig::default()
        };
        let info = rox_dock::PanelInfo::panel(serde_json::to_value(&picked).unwrap());
        let back: LyricsConfig = panel::config_from_info(&info);
        assert!(!back.translations);
        assert_eq!(back.translation.as_deref(), Some("ja-Latn"));
    }

    fn runs_of(sheet: &str) -> Vec<(String, Option<String>)> {
        let (lines, _) = lyrics::parse(sheet);
        let line = &lines[0];
        ruby_runs(&line.text, &line.ruby)
            .into_iter()
            .map(|(range, ruby)| {
                let reading = ruby.map(|r| line.ruby[r].reading.clone());
                (line.text[range].to_string(), reading)
            })
            .collect()
    }

    #[test]
    fn a_reading_keeps_its_base_whole_and_the_rest_breaks_where_it_may() {
        let runs = runs_of("[00:01.00]私[わたし]が発散[はっさん]して\n");
        let read: Vec<(&str, Option<&str>)> = runs
            .iter()
            .map(|(t, r)| (t.as_str(), r.as_deref()))
            .collect();
        assert_eq!(
            read,
            [
                ("私", Some("わたし")),
                ("が", None),
                ("発散", Some("はっさん")),
                ("し", None),
                ("て", None)
            ]
        );

        let runs = runs_of("[00:01.00]Tokyo 東京[とうきょう] night\n");
        let read: Vec<&str> = runs.iter().map(|(t, _)| t.as_str()).collect();
        assert_eq!(read, ["Tokyo ", "東京", " ", "night"]);
    }

    #[test]
    fn build_raises_runs_on_a_line_with_readings_and_words_without() {
        let (lines, _) = lyrics::parse("[00:01.00]<00:01.00>歌[うた]う<00:02.00>よ\n");
        let line = &lines[0];
        let pieces = |ruby| -> Vec<&str> {
            rise_pieces(line, ruby)
                .into_iter()
                .map(|range| &line.text[range])
                .collect()
        };

        assert_eq!(pieces(true), ["歌", "う", "よ"]);
        assert_eq!(
            pieces(false),
            ["歌う", "よ"],
            "readings off: the word stamps cut"
        );
    }

    #[test]
    fn the_picked_translation_shows_or_else_the_first() {
        let langs = vec!["en".to_string(), "ja-Latn".to_string()];
        assert_eq!(shown_language(&langs, None), Some("en"));
        assert_eq!(shown_language(&langs, Some("ja-Latn")), Some("ja-Latn"));
        assert_eq!(shown_language(&langs, Some("de")), Some("en"));
        assert_eq!(shown_language(&[], Some("en")), None);
    }

    #[test]
    fn voices_tint_apart_and_a_lone_voice_stays_plain() {
        let lyrics = Lyrics::from_text(
            "[00:01.00][v:A]a\n[00:02.00]all\n[00:03.00][v:B]b\n[00:04.00][v:A]a\n".into(),
            lyrics::Source::Tag,
        );
        let voices = voice_order(&lyrics);
        assert_eq!(voices, ["A", "B"]);

        let a = voice_tint(&voices, Some("A")).unwrap();
        let b = voice_tint(&voices, Some("B")).unwrap();
        assert_ne!(a, b);
        assert_eq!(
            voice_tint(&voices, None),
            None,
            "an unlabelled line is everyone's"
        );
        assert_eq!(voice_tint(&["A"], Some("A")), None);
    }

    #[test]
    fn a_stacked_row_adds_its_readings_and_translation_to_one_line_height() {
        let (font, line_h) = (20.0, 38.0);
        assert_eq!(row_height(font, line_h, false, false), line_h);
        assert_eq!(
            row_height(font, line_h, true, false),
            line_h + font * RUBY_ROW
        );
        assert_eq!(
            row_height(font, line_h, true, true),
            line_h + font * RUBY_ROW + font * TRANSLATION_SIZE * TRANSLATION_SPACING
        );

        // The pads around a stack leave the gap a plain line leaves, so the next line's
        // readings never sit closer to this translation than to their own text.
        let pad = stack_pad(font, line_h);
        assert!((2.0 * pad + font * STACK_LINE - line_h).abs() < 1e-3);
        let own = font * ((RUBY_ROW - RUBY_SIZE) + (STACK_LINE - 1.0)) / 2.0;
        assert!(2.0 * pad > own);
    }

    #[test]
    fn a_short_panel_drops_the_rows_it_cant_hold() {
        // The Default layout's Now Playing strip: 40 px, 12.92 px text at spacing 3.
        let fit = |room, font, spacing| {
            let fit = extras_fit(room, font, spacing);
            (fit.ruby, fit.translation, fit.backing)
        };
        assert_eq!(fit(40.0, 12.92, 3.0), (false, false, false));
        assert_eq!(fit(500.0, 22.0, 2.2), (true, true, true));
        assert_eq!(fit(0.0, 12.92, 3.0), (true, true, true), "no layout yet");

        let line_h = line_height(20.0, 2.0);
        let ruby_only = row_height(20.0, line_h, true, false);
        assert_eq!(fit(ruby_only, 20.0, 2.0), (true, false, false));
    }

    #[test]
    fn a_new_word_holds_the_accent_while_it_rises_and_then_settles() {
        let start = Instant::now();
        let after = |secs: f32| {
            glow(
                Some(start),
                start + std::time::Duration::from_secs_f32(secs),
            )
        };

        assert_eq!(after(0.0), 1.0);
        assert_eq!(after(WORD_RISE_SECS * 0.9), 1.0);

        let halfway = after(WORD_RISE_SECS + WORD_SETTLE_SECS / 2.0);
        assert!((halfway - 0.5).abs() < 0.01);

        assert_eq!(after(WORD_RISE_SECS + WORD_SETTLE_SECS * 1.1), 0.0);

        // A word lights up in its own voice's hue and settles into the line's color.
        let second = voice_tint(&["A", "B"], Some("B")).unwrap();
        let look = LineLook {
            font: 14.0,
            wrap: true,
            align: Align::Center,
            style: WordStyle::Build,
            sung: palette::text_bright(),
            unsung: palette::text_muted(),
            highlight: second,
        };
        assert_eq!(word_color(&[1.0], 0, &look), Some(second));
        assert_ne!(second, palette::accent());
        assert!(word_color(&[0.0], 0, &look).is_none());
        assert!(word_color(&[], 0, &look).is_none());
    }
}
