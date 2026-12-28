use std::time::{Duration, Instant};

use gpui::{
    AnyElement, AnyWindowHandle, App, Context, Div, ElementId, EntityId, EventEmitter, FocusHandle,
    Focusable, Font, MouseButton, MouseDownEvent, Pixels, Rgba, ScrollHandle, SharedString,
    Stateful, Subscription, Task, WeakEntity, Window, canvas, div, point, prelude::*, px, rems,
    svg,
};
use gpui_component::menu::PopupMenu;
use gpui_component::{Sizable, Size};
use rox_dock::{Panel, PanelEvent, TabPanel};
use rox_library::cue::{Origin, SourceId, TrackKey};
use rox_library::text_tags::first_name;
use serde::{Deserialize, Serialize};
use std::cell::Cell;
use std::rc::Rc;

use rox_core::fmt::fmt_track_no;
use rox_panel_api::piece_actions::{PieceActions, PiecePress, PieceSlot, tip_with};
use rox_panel_api::spin::{HOLD_BACK, Spinner};
use rox_panel_kit::bar_control;
use rox_services::play_error::Refusal;
use rox_services::plugin_favourites;
use rox_services::thumbs::Thumb;

use crate::assets::icons;
use crate::catalog::LibraryEvent;
use crate::design::{palette, tokens};
use crate::group_head;
use crate::marks::{MarkCache, Marks};
use crate::panel::{
    self, Align, AppState, DividerStyle, GapLength, PageBody, PanelChrome, PanelSettings, Query,
    ScrubState, Section, align_rows, justify,
};
use crate::panel_settings;
use crate::player::{fmt_time, observe_view};
use crate::settings::ui::{self as settings_ui, SmallButton};
use crate::source_browser::{open_link_button, open_plugins_button};
use crate::track_ui::track_columns::SourceMark;

use super::transport_panel;

mod settings_pages;

/// The settings page that lists the music servers.
const SERVERS_PAGE: &str = "settings-page-library";

#[derive(Clone, Copy, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum InfoPiece {
    #[serde(deserialize_with = "legacy_track_no_style")]
    TrackNo,
    Title,
    Duration,
    Artist,
    Album,
    Year,
    Genre,
    Quality,
    Next,
    Queued,
    ArtistScrobbles(ScrobbleStyle),
    TrackScrobbles(ScrobbleStyle),
    Output,
    Favourite,
    Rating,
    Source,
    Art,
    Spacer(GapLength),
    Divider(DividerStyle),
    Break,
}

impl InfoPiece {
    fn scrobble_style(self) -> Option<ScrobbleStyle> {
        match self {
            InfoPiece::ArtistScrobbles(style) | InfoPiece::TrackScrobbles(style) => Some(style),
            _ => None,
        }
    }

    /// How its action is saved. The gaps aren't there to press.
    fn action_slot(self) -> Option<PieceSlot> {
        match self {
            InfoPiece::TrackNo => Some(PieceSlot::readout("trackno")),
            InfoPiece::Title => Some(PieceSlot::readout("title")),
            InfoPiece::Duration => Some(PieceSlot::readout("duration")),
            InfoPiece::Artist => Some(PieceSlot::readout("artist")),
            InfoPiece::Album => Some(PieceSlot::readout("album")),
            InfoPiece::Year => Some(PieceSlot::readout("year")),
            InfoPiece::Genre => Some(PieceSlot::readout("genre")),
            InfoPiece::Quality => Some(PieceSlot::readout("quality")),
            InfoPiece::Next => Some(PieceSlot::readout("next")),
            InfoPiece::Queued => Some(PieceSlot::readout("queued")),
            InfoPiece::ArtistScrobbles(_) => Some(PieceSlot::readout("artistscrobbles")),
            InfoPiece::TrackScrobbles(_) => Some(PieceSlot::readout("trackscrobbles")),
            InfoPiece::Output => Some(PieceSlot::readout("output")),
            InfoPiece::Source => Some(PieceSlot::readout("source")),
            InfoPiece::Art => Some(PieceSlot::readout("art")),

            InfoPiece::Favourite => Some(PieceSlot::button("favourite")),
            InfoPiece::Rating => Some(PieceSlot::button("rating")),

            InfoPiece::Spacer(_) | InfoPiece::Divider(_) | InfoPiece::Break => None,
        }
    }
}

impl panel::ArrangeItem for InfoPiece {
    fn catalog() -> &'static [panel::ArrangeSpec<Self>] {
        ITEMS
    }
}

const ITEMS: &[panel::ArrangeSpec<InfoPiece>] = &[
    panel::ArrangeSpec {
        key: "info-item-track-no",
        icon: Some(icons::LIST_MUSIC),
        value: InfoPiece::TrackNo,
        repeats: false,
        variants: &[],
    },
    panel::ArrangeSpec {
        key: "info-item-title",
        icon: Some(icons::MUSIC),
        value: InfoPiece::Title,
        repeats: false,
        variants: &[],
    },
    panel::ArrangeSpec {
        key: "info-item-duration",
        icon: Some(icons::CLOCK),
        value: InfoPiece::Duration,
        repeats: false,
        variants: &[],
    },
    panel::ArrangeSpec {
        key: "head-piece-artist",
        icon: Some(icons::MIC),
        value: InfoPiece::Artist,
        repeats: false,
        variants: &[],
    },
    panel::ArrangeSpec {
        key: "head-piece-album",
        icon: Some(icons::DISC),
        value: InfoPiece::Album,
        repeats: false,
        variants: &[],
    },
    panel::ArrangeSpec {
        key: "head-piece-year",
        icon: Some(icons::CALENDAR),
        value: InfoPiece::Year,
        repeats: false,
        variants: &[],
    },
    panel::ArrangeSpec {
        key: "head-piece-genre",
        icon: Some(icons::TAG),
        value: InfoPiece::Genre,
        repeats: false,
        variants: &[],
    },
    panel::ArrangeSpec {
        key: "head-piece-quality",
        icon: Some(icons::AUDIO_WAVEFORM),
        value: InfoPiece::Quality,
        repeats: false,
        variants: &[],
    },
    panel::ArrangeSpec {
        key: "info-item-next",
        icon: Some(icons::SKIP_FORWARD),
        value: InfoPiece::Next,
        repeats: false,
        variants: &[],
    },
    panel::ArrangeSpec {
        key: "info-item-queued",
        icon: Some(icons::LAYERS),
        value: InfoPiece::Queued,
        repeats: false,
        variants: &[],
    },
    panel::ArrangeSpec {
        key: "info-item-artist-scrobbles",
        icon: Some(icons::ACTIVITY),
        value: InfoPiece::ArtistScrobbles(ScrobbleStyle::Text),
        repeats: false,
        variants: &[
            panel::ArrangeVariant {
                key: "track-info-scrobble-style-text",
                value: InfoPiece::ArtistScrobbles(ScrobbleStyle::Text),
            },
            panel::ArrangeVariant {
                key: "track-info-scrobble-style-badge",
                value: InfoPiece::ArtistScrobbles(ScrobbleStyle::Badge),
            },
            panel::ArrangeVariant {
                key: "track-info-scrobble-style-labelled",
                value: InfoPiece::ArtistScrobbles(ScrobbleStyle::LabelledBadge),
            },
        ],
    },
    panel::ArrangeSpec {
        key: "info-item-track-scrobbles",
        icon: Some(icons::HASH),
        value: InfoPiece::TrackScrobbles(ScrobbleStyle::Text),
        repeats: false,
        variants: &[
            panel::ArrangeVariant {
                key: "track-info-scrobble-style-text",
                value: InfoPiece::TrackScrobbles(ScrobbleStyle::Text),
            },
            panel::ArrangeVariant {
                key: "track-info-scrobble-style-badge",
                value: InfoPiece::TrackScrobbles(ScrobbleStyle::Badge),
            },
            panel::ArrangeVariant {
                key: "track-info-scrobble-style-labelled",
                value: InfoPiece::TrackScrobbles(ScrobbleStyle::LabelledBadge),
            },
        ],
    },
    panel::ArrangeSpec {
        key: "info-item-output",
        icon: Some(icons::VOLUME_2),
        value: InfoPiece::Output,
        repeats: false,
        variants: &[],
    },
    panel::ArrangeSpec {
        key: "info-item-favourite",
        icon: Some(icons::HEART),
        value: InfoPiece::Favourite,
        repeats: false,
        variants: &[],
    },
    panel::ArrangeSpec {
        key: "info-item-rating",
        icon: Some(icons::STAR),
        value: InfoPiece::Rating,
        repeats: false,
        variants: &[],
    },
    panel::ArrangeSpec {
        key: "source-icon",
        icon: Some(icons::PLUG),
        value: InfoPiece::Source,
        repeats: false,
        variants: &[],
    },
    panel::ArrangeSpec {
        key: "head-piece-art",
        icon: Some(icons::IMAGE),
        value: InfoPiece::Art,
        repeats: false,
        variants: &[],
    },
    rox_panel_api::spacer_spec!(InfoPiece::Spacer),
    rox_panel_api::divider_spec!(InfoPiece::Divider),
];

fn stock_items(align: Align, chip: bool) -> Vec<InfoPiece> {
    let mut items = vec![
        InfoPiece::TrackNo,
        InfoPiece::Title,
        InfoPiece::Duration,
        InfoPiece::Artist,
        InfoPiece::Album,
    ];
    if chip {
        if align != Align::Left {
            items.insert(0, InfoPiece::Spacer(GapLength::Stretch));
        }
        if align != Align::Right {
            items.push(InfoPiece::Spacer(GapLength::Stretch));
        }
        items.push(InfoPiece::Output);
    }
    items
}

#[derive(Clone, Serialize, Deserialize)]
#[serde(from = "TrackInfoConfigDump")]
pub struct TrackInfoConfig {
    #[serde(flatten)]
    pub chrome: PanelChrome,
    #[serde(default)]
    pub align: Align,
    #[serde(default)]
    pub marquee: MarqueeMode,
    #[serde(default = "default_marquee_speed")]
    pub marquee_speed: f32,
    #[serde(default = "default_marquee_delay")]
    pub marquee_delay: f32,
    #[serde(default)]
    pub swap: bool,
    #[serde(default = "default_swap_secs")]
    pub swap_secs: f32,
    #[serde(default = "default_output_tint")]
    pub output_tint: bool,
    #[serde(serialize_with = "panel::serialize_items")]
    pub items: Vec<InfoPiece>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub scales: Vec<f32>,
    /// The command a double-click on each piece runs.
    #[serde(default, skip_serializing_if = "PieceActions::is_empty")]
    pub piece_actions: PieceActions,
}

impl Default for TrackInfoConfig {
    fn default() -> Self {
        TrackInfoConfig {
            chrome: PanelChrome::default(),
            align: Align::default(),
            marquee: MarqueeMode::default(),
            marquee_speed: default_marquee_speed(),
            marquee_delay: default_marquee_delay(),
            swap: false,
            swap_secs: default_swap_secs(),
            output_tint: default_output_tint(),
            items: stock_items(Align::default(), true),
            scales: Vec::new(),
            piece_actions: PieceActions::default(),
        }
    }
}

pub fn builtin_presets() -> Vec<(&'static str, TrackInfoConfig)> {
    use InfoPiece::*;

    vec![
        (
            "track-info-preset-ticker",
            TrackInfoConfig {
                marquee: MarqueeMode::Loop,
                marquee_speed: 40.0,
                items: vec![Artist, Title, Album],
                ..TrackInfoConfig::default()
            },
        ),
        (
            "track-info-preset-stacked",
            TrackInfoConfig {
                marquee: MarqueeMode::Scroll,
                items: vec![Art, Title, Break, Artist, Album],
                ..TrackInfoConfig::default()
            },
        ),
        (
            "track-info-preset-technical",
            TrackInfoConfig {
                items: vec![
                    TrackNo,
                    Title,
                    Duration,
                    Spacer(GapLength::Stretch),
                    Quality,
                    Break,
                    Artist,
                    Album,
                    Year,
                    Genre,
                    Spacer(GapLength::Stretch),
                    Output,
                ],
                ..TrackInfoConfig::default()
            },
        ),
        (
            "track-info-preset-rotating",
            TrackInfoConfig {
                align: Align::Center,
                swap: true,
                swap_secs: 5.0,
                marquee: MarqueeMode::Scroll,
                items: vec![Title, Break, Artist, Break, Album, Year],
                ..TrackInfoConfig::default()
            },
        ),
    ]
}

#[derive(Deserialize)]
struct TrackInfoConfigDump {
    #[serde(flatten)]
    chrome: PanelChrome,
    #[serde(default)]
    align: Align,
    #[serde(default)]
    marquee: MarqueeMode,
    #[serde(default = "default_marquee_speed")]
    marquee_speed: f32,
    #[serde(default = "default_marquee_delay")]
    marquee_delay: f32,
    #[serde(default)]
    swap: bool,
    #[serde(default = "default_swap_secs")]
    swap_secs: f32,
    #[serde(default = "default_show_output")]
    show_output: bool,
    #[serde(default = "default_output_tint")]
    output_tint: bool,
    #[serde(default)]
    scrobble_style: ScrobbleStyle,
    #[serde(default)]
    items: Option<Vec<panel::SavedItem<InfoPiece>>>,
    #[serde(default)]
    scales: Vec<f32>,
    #[serde(default)]
    piece_actions: PieceActions,
}

impl From<TrackInfoConfigDump> for TrackInfoConfig {
    fn from(dump: TrackInfoConfigDump) -> Self {
        let items = dump
            .items
            .map(|items| items.into_iter().map(|item| item.0).collect::<Vec<_>>());
        let items = match items {
            Some(items) => items
                .split(|i| matches!(i, InfoPiece::Break))
                .map(|row| panel::dedup(ITEMS, row.to_vec()))
                .collect::<Vec<_>>()
                .join(&InfoPiece::Break),

            None if dump.swap => {
                let mut rows = vec![
                    vec![InfoPiece::TrackNo, InfoPiece::Title, InfoPiece::Duration],
                    vec![InfoPiece::Artist, InfoPiece::Album],
                ];
                if dump.show_output {
                    for row in &mut rows {
                        row.push(InfoPiece::Spacer(GapLength::Stretch));
                        row.push(InfoPiece::Output);
                    }
                }
                rows.join(&InfoPiece::Break)
            }
            None => stock_items(dump.align, dump.show_output),
        };

        let legacy = dump.scrobble_style;
        let items = items
            .into_iter()
            .map(|piece| match piece {
                InfoPiece::ArtistScrobbles(ScrobbleStyle::Text) => {
                    InfoPiece::ArtistScrobbles(legacy)
                }
                InfoPiece::TrackScrobbles(ScrobbleStyle::Text) => InfoPiece::TrackScrobbles(legacy),
                piece => piece,
            })
            .collect();

        TrackInfoConfig {
            chrome: dump.chrome,
            align: dump.align,
            marquee: dump.marquee,
            marquee_speed: dump.marquee_speed,
            marquee_delay: dump.marquee_delay,
            swap: dump.swap,
            swap_secs: dump.swap_secs,
            output_tint: dump.output_tint,
            items,
            scales: dump.scales,
            piece_actions: dump.piece_actions,
        }
    }
}

/// The text lines a refusal gets with its button under them, or None to keep both in one row.
/// `unit` is the size of one unscaled pixel.
fn refusal_lines(room: gpui::Size<Pixels>, unit: f32) -> Option<usize> {
    const LINE: f32 = 22.;
    const BUTTON: f32 = 32.;
    const MOST: usize = 5;

    let lines = (f32::from(room.height) / unit - BUTTON) / LINE;
    (lines >= 1.).then(|| (lines as usize).min(MOST))
}

/// `text` in at most `lines` wrapped lines. GPUI's own clamp guesses the cut from the total width,
/// so the rest a wrapped line leaves empty costs it the ellipsis.
fn cut_to_lines(
    text: SharedString,
    lines: usize,
    width: Pixels,
    font: Font,
    size: Pixels,
    window: &Window,
) -> SharedString {
    let mut wrapper = window.text_system().line_wrapper(font, size);
    let mut fits = |text: &str| {
        let fragments = [gpui::LineFragment::text(text)];
        wrapper.wrap_line(&fragments, width).count() < lines
    };

    if fits(&text) {
        return text;
    }

    let ends: Vec<usize> = text.char_indices().map(|(at, _)| at).collect();
    let cut = |end: usize| format!("{}…", text[..end].trim_end());
    let kept = ends.partition_point(|&end| fits(&cut(end)));

    cut(ends[kept.saturating_sub(1)]).into()
}

fn refusal_button(refusal: &Refusal) -> SmallButton {
    if let Some(link) = refusal.link.clone() {
        return open_link_button(link);
    }

    if refusal.off {
        return open_plugins_button();
    }

    if Origin::of(&refusal.source) != Origin::Plugin {
        return settings_ui::small_button(
            rox_i18n::t!("track-info-open-library-settings"),
            icons::SETTINGS,
            false,
            |_, window, cx| panel_settings::open_app_page(SERVERS_PAGE, window, cx),
        );
    }

    let source = refusal.source.clone();
    settings_ui::small_button(
        rox_i18n::t!("track-info-open-source", source = refusal.name.to_string()),
        icons::PLUG,
        false,
        move |_, _, cx| rox_panel_api::openers::open_source(source.clone(), cx),
    )
}

fn refusal_face(
    refusal: &Refusal,
    short: SharedString,
    full: SharedString,
    lines: Option<usize>,
    align: Align,
) -> Div {
    let text = panel::Tip::keyed("refusal", full).apply(
        div()
            .debug_selector(|| "refusal-text".into())
            .min_w_0()
            .max_w_full()
            .text_color(palette::text_muted())
            .map(|d| match lines {
                Some(lines) => d.line_clamp(lines),

                None => {
                    // The button keeps its label for as long as the text has room to give.
                    // An ellipsis always stays, since the full message is in its tooltip.
                    let mut d = d.truncate().min_w(palette::scaled_px(16.));
                    d.style().flex_shrink = Some(CUT_FROM_END);
                    d
                }
            })
            .child(short),
    );
    let button = bar_control(refusal_button(refusal).shrinks())
        .debug_selector(|| "refusal-button".into())
        .min_w_0()
        .max_w_full();

    div()
        .flex_1()
        .min_w_0()
        .flex()
        .gap(tokens::SPACE_SM)
        .map(|d| match lines {
            Some(_) => panel::items(d.flex_col(), align).map(|d| match align {
                Align::Left => d,
                Align::Center => d.text_center(),
                Align::Right => d.text_right(),
            }),

            None => justify(d.items_center(), align),
        })
        .child(text)
        .child(button)
}

struct OutputTooltip(SharedString);

impl Render for OutputTooltip {
    fn render(&mut self, _window: &mut Window, _cx: &mut Context<Self>) -> impl IntoElement {
        div()
            .p(tokens::SPACE_SM)
            .max_w(px(320.))
            .rounded(tokens::RADIUS)
            .border_1()
            .border_color(palette::border())
            .bg(palette::bg_menu_opaque())
            .shadow_md()
            .text_xs()
            .text_color(palette::text())
            .child(self.0.clone())
    }
}

#[derive(Clone, Copy, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum MarqueeMode {
    #[default]
    Off,
    Scroll,
    Loop,
}

#[derive(Clone, Copy, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum ScrobbleStyle {
    #[default]
    Text,
    Badge,
    LabelledBadge,
}

/// A saved layout may hold a style beside the Track No piece, `"variant": "plain"`. Its two
/// names read back as the one piece.
fn legacy_track_no_style<'de, D: serde::Deserializer<'de>>(
    deserializer: D,
) -> Result<(), D::Error> {
    match String::deserialize(deserializer)?.as_str() {
        "padded" | "plain" => Ok(()),

        other => Err(serde::de::Error::unknown_variant(
            other,
            &["padded", "plain"],
        )),
    }
}

const MARQUEE_SPEED_MIN: f32 = 10.0;
const MARQUEE_SPEED_MAX: f32 = 120.0;

fn default_marquee_speed() -> f32 {
    30.0
}

const SWAP_SECS_MIN: f32 = 1.0;
const SWAP_SECS_MAX: f32 = 15.0;

fn default_swap_secs() -> f32 {
    4.0
}

const MARQUEE_DELAY_MIN: f32 = 0.0;
const MARQUEE_DELAY_MAX: f32 = 10.0;

fn default_show_output() -> bool {
    true
}

fn default_output_tint() -> bool {
    true
}

fn default_marquee_delay() -> f32 {
    2.0
}

const MARQUEE_GAP: f32 = 48.0;
const SWAP_FADE_SECS: f32 = 0.4;

const ROW_SCALE_MIN: f32 = 0.5;
const ROW_SCALE_MAX: f32 = 3.0;

struct MarqueeScroll {
    handle: ScrollHandle,
    offset: f32,
    dir: f32,
    hold: f32,
    delay: f32,
    last_tick: Instant,
    looping: bool,
    cycling: bool,
    crawl_done: bool,
}

impl MarqueeScroll {
    fn new() -> Self {
        MarqueeScroll {
            handle: ScrollHandle::new(),
            offset: 0.0,
            dir: 1.0,
            hold: default_marquee_delay(),
            delay: default_marquee_delay(),
            last_tick: Instant::now(),
            looping: false,
            cycling: false,
            crawl_done: false,
        }
    }

    fn reset(&mut self) {
        self.offset = 0.0;
        self.dir = 1.0;
        self.hold = self.delay;
        self.last_tick = Instant::now();
        self.looping = false;
        self.crawl_done = false;
    }

    fn advance(&mut self, overflow: f32, speed: f32, park: bool) {
        let elapsed = self.last_tick.elapsed().as_secs_f32();
        self.last_tick = Instant::now();

        if self.hold > 0.0 {
            self.hold -= elapsed;
            return;
        }
        let dt = elapsed.min(0.1);
        if park && self.offset >= overflow {
            self.crawl_done = true;
            return;
        }
        self.offset += self.dir * speed * dt;
        if self.offset >= overflow {
            self.offset = overflow;
            self.hold = self.delay;
            if !park {
                self.dir = -1.0;
            }
        } else if self.offset <= 0.0 {
            self.offset = 0.0;
            self.dir = 1.0;
            self.hold = self.delay;
        }
    }

    fn advance_loop(&mut self, period: f32, speed: f32) {
        let dt = self.last_tick.elapsed().as_secs_f32().min(0.1);
        self.last_tick = Instant::now();
        self.offset += speed * dt;
        if self.offset >= period {
            self.offset -= period;
        }
    }

    fn freeze(&mut self) {
        self.last_tick = Instant::now();
    }

    fn motion(&self) -> Motion {
        if self.hold > 0.0 {
            Motion::Resting(self.hold)
        } else if self.crawl_done {
            Motion::Still
        } else {
            Motion::Crawling
        }
    }
}

#[derive(Clone, Copy, PartialEq, Debug)]
enum Motion {
    Still,
    Resting(f32),
    Crawling,
}

impl Motion {
    fn and(self, other: Motion) -> Motion {
        match (self, other) {
            (Motion::Crawling, _) | (_, Motion::Crawling) => Motion::Crawling,
            (Motion::Resting(a), Motion::Resting(b)) => Motion::Resting(a.min(b)),
            (Motion::Resting(secs), Motion::Still) | (Motion::Still, Motion::Resting(secs)) => {
                Motion::Resting(secs)
            }
            (Motion::Still, Motion::Still) => Motion::Still,
        }
    }
}

struct RowCycle {
    ix: usize,
    at: Instant,
    fade_at: Option<Instant>,
}

impl RowCycle {
    fn new() -> Self {
        RowCycle {
            ix: 0,
            at: Instant::now(),
            fade_at: None,
        }
    }

    fn reset(&mut self) {
        *self = RowCycle::new();
    }

    /// Reduce Motion's cycle: a cut every `period`, and the seconds until the next one.
    fn hold(&mut self, period: f32, rows: usize) -> (usize, f32) {
        if self.ix >= rows {
            self.reset();
        }

        let t = self.at.elapsed().as_secs_f32();
        if t < period {
            return (self.ix, period - t);
        }

        self.ix = (self.ix + 1) % rows;
        self.at = Instant::now();
        self.fade_at = None;
        (self.ix, period)
    }
}

/// A track opening with nothing playing yet: when it began and the line that says so.
struct Opening {
    since: Instant,
    line: SharedString,
}

/// The cross-fade from the opening line to the track once it plays.
struct Reveal {
    at: Instant,
    line: SharedString,
    from: f32,
}

fn smooth(u: f32) -> f32 {
    u * u * (3.0 - 2.0 * u)
}

/// The track's opacity and what's left of the opening line's, `t` of the way through the reveal.
/// The line is gone before the track comes in, so the two never sit over each other.
fn reveal_alphas(t: f32) -> (f32, f32) {
    let out = smooth((t * 2.0).min(1.0));
    let into = smooth((t * 2.0 - 1.0).clamp(0.0, 1.0));
    (into, 1.0 - out)
}

/// How far the opening line has faded in. A track that opens inside the hold-back never shows it.
fn opening_alpha(waited: Duration, still: bool) -> f32 {
    let Some(shown) = waited.checked_sub(HOLD_BACK) else {
        return 0.0;
    };

    if still {
        return 1.0;
    }

    smooth((shown.as_secs_f32() / tokens::EASE_SECS).min(1.0))
}

struct PieceTexts {
    trackno: Option<String>,
    title: Option<String>,
    duration: Option<String>,
    artist: Option<String>,
    album: Option<String>,
    year: Option<String>,
    genre: Option<String>,
    quality: Option<String>,
    next: Option<String>,
    queued: Option<String>,
    artist_scrobbles: Option<CountText>,
    track_scrobbles: Option<CountText>,
}

impl PieceTexts {
    fn scrobbles(&self, piece: InfoPiece) -> Option<&CountText> {
        match piece {
            InfoPiece::ArtistScrobbles(_) => self.artist_scrobbles.as_ref(),
            InfoPiece::TrackScrobbles(_) => self.track_scrobbles.as_ref(),
            _ => None,
        }
    }
}

struct CountText {
    line: String,
    count: String,
}

#[derive(Clone, PartialEq)]
struct ScrobbleAsk {
    username: String,
    artist: String,
    title: Option<String>,
    artist_count: bool,
}

#[derive(Clone, Copy, Default)]
struct ScrobbleCounts {
    artist: Option<u64>,
    track: Option<u64>,
}

static FETCHED: std::sync::Mutex<Option<(ScrobbleAsk, ScrobbleCounts)>> =
    std::sync::Mutex::new(None);

/// Neighboring pieces in one color, which read as one text.
struct Segment {
    muted: bool,
    /// Each piece with its text. The note at the end of a queue isn't one.
    parts: Vec<(Option<InfoPiece>, String)>,
}

impl Segment {
    fn joint(&self) -> &'static str {
        if self.muted { " - " } else { " " }
    }

    fn text(&self) -> String {
        let texts: Vec<&str> = self.parts.iter().map(|(_, text)| text.as_str()).collect();
        texts.join(self.joint())
    }
}

enum RowBit {
    Run(Vec<Segment>),
    Fixed(InfoPiece),
    /// The icon of the track's source.
    Glyph,
    Badge(InfoPiece, String),
}

/// `glyph` is the piece the source's icon goes with, None for a track that has no icon.
fn row_bits(pieces: &[InfoPiece], texts: &PieceTexts, glyph: Option<InfoPiece>) -> Vec<RowBit> {
    let mut bits = Vec::new();
    let mut run: Vec<Segment> = Vec::new();

    let mut marked_at = None;
    for piece in pieces {
        let text = match piece {
            InfoPiece::TrackNo => texts.trackno.clone().map(|t| (t, false)),
            InfoPiece::Title => texts.title.clone().map(|t| (t, false)),
            InfoPiece::Duration => texts.duration.clone().map(|t| (t, false)),
            InfoPiece::Artist => texts.artist.clone().map(|t| (t, true)),
            InfoPiece::Album => texts.album.clone().map(|t| (t, true)),
            InfoPiece::Year => texts.year.clone().map(|t| (t, true)),
            InfoPiece::Genre => texts.genre.clone().map(|t| (t, true)),
            InfoPiece::Quality => texts.quality.clone().map(|t| (t, true)),
            InfoPiece::Next => texts.next.clone().map(|t| (t, true)),
            InfoPiece::Queued => texts.queued.clone().map(|t| (t, true)),
            InfoPiece::ArtistScrobbles(_) | InfoPiece::TrackScrobbles(_) => texts
                .scrobbles(*piece)
                .map(|count| (count.line.clone(), true)),
            InfoPiece::Output
            | InfoPiece::Favourite
            | InfoPiece::Rating
            | InfoPiece::Art
            | InfoPiece::Spacer(_)
            | InfoPiece::Divider(_) => {
                if !run.is_empty() {
                    bits.push(RowBit::Run(std::mem::take(&mut run)));
                }
                bits.push(RowBit::Fixed(*piece));
                continue;
            }

            InfoPiece::Source => {
                if glyph != Some(InfoPiece::Source) {
                    continue;
                }

                if !run.is_empty() {
                    bits.push(RowBit::Run(std::mem::take(&mut run)));
                }
                bits.push(RowBit::Glyph);
                continue;
            }

            InfoPiece::Break => continue,
        };
        let Some((text, muted)) = text else { continue };

        if piece
            .scrobble_style()
            .is_some_and(|style| style != ScrobbleStyle::Text)
            && let Some(count) = texts.scrobbles(*piece)
        {
            if !run.is_empty() {
                bits.push(RowBit::Run(std::mem::take(&mut run)));
            }
            bits.push(RowBit::Badge(*piece, count.count.clone()));
            continue;
        }

        if glyph == Some(*piece) {
            marked_at = Some(bits.len());
        }

        match run.last_mut() {
            Some(segment) if segment.muted == muted => segment.parts.push((Some(*piece), text)),

            _ => run.push(Segment {
                muted,
                parts: vec![(Some(*piece), text)],
            }),
        }
    }
    if !run.is_empty() {
        bits.push(RowBit::Run(run));
    }

    if let Some(at) = marked_at {
        bits.insert(at + 1, RowBit::Glyph);
    }

    bits
}

fn scrobble_styles(items: &[InfoPiece]) -> Vec<ScrobbleStyle> {
    items
        .iter()
        .filter_map(|piece| piece.scrobble_style())
        .collect()
}

fn editor_rows(items: &[InfoPiece]) -> Vec<Vec<InfoPiece>> {
    items
        .split(|i| matches!(i, InfoPiece::Break))
        .map(|row| row.to_vec())
        .collect()
}

pub struct TrackInfoPanel {
    state: AppState,
    config: TrackInfoConfig,
    meta: Option<(TrackKey, u64, Option<rox_library::store::TrackMeta>)>,
    queue_info: Option<((u64, u64), usize, Option<String>)>,
    scrobbles: Option<(ScrobbleAsk, ScrobbleCounts)>,
    scrobbles_pending: Option<ScrobbleAsk>,
    marks: MarkCache,
    /// The playing track's source, good until the plugins change or the library does.
    source: Option<(SourceId, u64, SourceMark)>,
    marquees: Vec<MarqueeScroll>,
    cycle: RowCycle,
    marquee_key: Option<TrackKey>,
    rest_wake: Option<Task<()>>,
    opening: Option<Opening>,
    reveal: Option<Reveal>,
    opening_wake: Option<Task<()>>,
    /// The room a refusal had when it was last drawn, which picks its layout.
    refusal_room: Rc<Cell<gpui::Size<Pixels>>>,
    speed_scrub: ScrubState,
    delay_scrub: ScrubState,
    swap_scrub: ScrubState,
    scale_scrubs: Vec<ScrubState>,
    value_edit: panel::ValueEdit,
    focus: FocusHandle,
    tab_panel: Option<WeakEntity<TabPanel>>,
    /// The window the panel draws in, for its settings, which draw in a window of their own.
    window: Option<AnyWindowHandle>,
    _player_changed: Subscription,
    _library_changed: Subscription,
}

impl TrackInfoPanel {
    pub fn new(state: AppState, config: TrackInfoConfig, cx: &mut Context<Self>) -> Self {
        let _player_changed = observe_view(&state.player, cx);
        let _library_changed = cx.subscribe(
            &state.library,
            |this: &mut Self, library, event: &LibraryEvent, cx| {
                if matches!(event, LibraryEvent::PlaylistsChanged) {
                    this.marks.apply(event, library.read(cx));
                    cx.notify();
                    return;
                }

                if matches!(event, LibraryEvent::Rated) {
                    this.meta = None;
                    cx.notify();
                    return;
                }
                if !matches!(event, LibraryEvent::Updated) {
                    return;
                }
                this.meta = None;
                this.queue_info = None;
                this.source = None;
                this.marks.clear();
                cx.notify();
            },
        );
        TrackInfoPanel {
            state,
            config,
            meta: None,
            queue_info: None,
            scrobbles: None,
            scrobbles_pending: None,
            marks: MarkCache::default(),
            source: None,
            marquees: Vec::new(),
            cycle: RowCycle::new(),
            marquee_key: None,
            rest_wake: None,
            opening: None,
            reveal: None,
            opening_wake: None,
            refusal_room: Rc::default(),
            speed_scrub: ScrubState::default(),
            delay_scrub: ScrubState::default(),
            swap_scrub: ScrubState::default(),
            scale_scrubs: Vec::new(),
            value_edit: panel::ValueEdit::default(),
            focus: cx.focus_handle().tab_stop(true),
            tab_panel: None,
            window: None,
            _player_changed,
            _library_changed,
        }
    }

    fn config_menu(
        &self,
        menu: PopupMenu,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> PopupMenu {
        let state = self.state.clone();
        let menu = panel::copy_submenu(
            menu,
            window,
            cx,
            Rc::new(move |cx: &App| panel::CopyText::playing(&state, cx).into_iter().collect()),
        );
        let playing = self.state.player.read(cx).now_playing();
        match playing.and_then(|now| panel::plugin_item(&now.key)) {
            Some((source, item)) => panel::link_items(menu, &source, item),
            None => menu,
        }
    }

    fn reset_marquees(&mut self) {
        for marquee in &mut self.marquees {
            marquee.reset();
        }
        self.cycle.reset();
    }

    fn advance_cycle(
        &mut self,
        mode: MarqueeMode,
        dwell: f32,
        row_runs: &[std::ops::Range<usize>],
        window: &mut Window,
    ) -> (usize, f32) {
        window.request_animation_frame();
        let smooth = |u: f32| u * u * (3.0 - 2.0 * u);

        if self.cycle.ix >= row_runs.len() {
            self.cycle.reset();
        }
        let t = self.cycle.at.elapsed().as_secs_f32();
        let done = if mode == MarqueeMode::Scroll {
            let dwelled = t >= SWAP_FADE_SECS + dwell;
            self.marquees[row_runs[self.cycle.ix].clone()]
                .iter()
                .all(|marquee| {
                    if f32::from(marquee.handle.max_offset().width) <= 0.0 {
                        dwelled
                    } else {
                        marquee.crawl_done
                    }
                })
        } else {
            t >= SWAP_FADE_SECS + dwell
        };
        if done && self.cycle.fade_at.is_none() {
            self.cycle.fade_at = Some(Instant::now());
        }
        if let Some(fade_at) = self.cycle.fade_at {
            let out = fade_at.elapsed().as_secs_f32();
            if out >= SWAP_FADE_SECS {
                self.cycle.ix = (self.cycle.ix + 1) % row_runs.len();
                self.cycle.at = Instant::now();
                self.cycle.fade_at = None;
                for marquee in &mut self.marquees[row_runs[self.cycle.ix].clone()] {
                    marquee.reset();
                }
                return (self.cycle.ix, 0.0);
            }
            return (self.cycle.ix, smooth(1.0 - out / SWAP_FADE_SECS));
        }
        (self.cycle.ix, smooth((t / SWAP_FADE_SECS).min(1.0)))
    }

    fn set_marquee_speed(&mut self, speed: f32, cx: &mut Context<Self>) {
        self.config.marquee_speed = speed;
        cx.notify();
    }

    fn set_marquee_delay(&mut self, delay: f32, cx: &mut Context<Self>) {
        self.config.marquee_delay = delay;
        cx.notify();
    }

    fn set_swap_secs(&mut self, secs: f32, cx: &mut Context<Self>) {
        self.config.swap_secs = secs;
        cx.notify();
    }

    fn meta_for(&mut self, key: &TrackKey, cx: &App) -> Option<&rox_library::store::TrackMeta> {
        let live_rev = self.state.player.read(cx).title_rev().unwrap_or(0);
        let stale = match self.meta.as_ref() {
            Some((cached, rev, _)) => cached != key || *rev != live_rev,
            None => true,
        };

        if stale {
            let row = self.state.library.read(cx).meta_for_key(key);
            let meta = self.state.player.read(cx).live_over(row);
            self.meta = Some((key.clone(), live_rev, meta));
        }

        self.meta.as_ref().and_then(|(.., meta)| meta.as_ref())
    }

    fn queue_info(&mut self, cx: &App) -> (usize, Option<String>) {
        let player = self.state.player.read(cx);
        let rev = player.queue_version().unwrap_or_default();
        if self.queue_info.as_ref().map(|(r, ..)| *r) != Some(rev) {
            let count = player.queued_count();
            let next = player.queued_up_to(1).first().map(|entry| {
                let key = player.key_for(entry);
                let meta = self.state.library.read(cx).meta_for_key(&key);
                match meta {
                    Some(meta) if !meta.title.is_empty() && !meta.artist.is_empty() => {
                        format!("{} - {}", meta.title, meta.artist)
                    }
                    Some(meta) if !meta.title.is_empty() => meta.title,

                    _ => key
                        .path
                        .file_stem()
                        .map(|s| s.to_string_lossy().into_owned())
                        .unwrap_or_else(|| key.path.display().to_string()),
                }
            });
            self.queue_info = Some((rev, count, next));
        }
        let (_, count, next) = self.queue_info.as_ref().unwrap();
        (*count, next.clone())
    }

    fn scrobbles_blocked(&self, cx: &App) -> Option<SharedString> {
        if scrobble_styles(&self.config.items).is_empty() {
            return None;
        }
        if self.state.scrobbler.read(cx).username().is_empty() {
            return Some(rox_i18n::t!(
                "track-info-scrobbles-need-account",
                page = rox_i18n::t!("settings-page-integrations").to_string()
            ));
        }
        if !rox_net::providers::artist_online() {
            return Some(rox_i18n::t!(
                "track-info-scrobbles-need-lookups",
                page = rox_i18n::t!("settings-page-providers").to_string()
            ));
        }

        rox_services::lastfm::pro_refused_note()
    }

    fn scrobbles_for(&mut self, ask: ScrobbleAsk, cx: &mut Context<Self>) -> ScrobbleCounts {
        if let Some((held, counts)) = &self.scrobbles
            && *held == ask
        {
            return *counts;
        }
        if self.scrobbles_pending.as_ref() == Some(&ask) {
            return ScrobbleCounts::default();
        }

        // A sent copy shows what the panel it was sent from fetched, and asks Last.fm nothing.
        if rox_panel_api::share::mirrored(cx.entity_id()) {
            let fetched = FETCHED.lock().unwrap_or_else(|e| e.into_inner());
            return match fetched.as_ref() {
                Some((held, counts)) if *held == ask => *counts,
                _ => ScrobbleCounts::default(),
            };
        }

        self.scrobbles_pending = Some(ask.clone());
        cx.spawn(async move |this, cx| {
            let fetch = ask.clone();
            let counts = cx
                .background_executor()
                .spawn(async move {
                    let quiet = |result: Result<Option<u64>, String>| {
                        result.unwrap_or_else(|e| {
                            log::debug!("track info: scrobbles: {e}");
                            None
                        })
                    };
                    let user_plays = rox_net::providers::lastfm::user_plays;

                    ScrobbleCounts {
                        artist: fetch
                            .artist_count
                            .then(|| quiet(user_plays(&fetch.artist, None, &fetch.username)))
                            .flatten(),
                        track: fetch.title.as_deref().and_then(|title| {
                            quiet(user_plays(&fetch.artist, Some(title), &fetch.username))
                        }),
                    }
                })
                .await;

            this.update(cx, |this, cx| {
                if this.scrobbles_pending.as_ref() != Some(&ask) {
                    return;
                }
                this.scrobbles_pending = None;
                *FETCHED.lock().unwrap_or_else(|e| e.into_inner()) = Some((ask.clone(), counts));
                this.scrobbles = Some((ask, counts));
                cx.notify();
            })
            .ok();
        })
        .detach();

        ScrobbleCounts::default()
    }

    fn favourite_for(&mut self, key: &TrackKey, cx: &App) -> Marks {
        self.marks.resolve(key, self.state.library.read(cx))
    }

    fn favourite_heart(
        &self,
        marks: Marks,
        scale: f32,
        press: Option<&PiecePress>,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let toggle = marks.id.map(|id| {
            cx.listener(move |this: &mut Self, _: &MouseDownEvent, _, cx| {
                plugin_favourites::toggle(&this.state.library, id, cx);
            })
        });
        heart(marks, scale, &self.focus, press, toggle).into_any_element()
    }

    fn rating_stars(&self, id: Option<i64>, value: u8, _cx: &mut Context<Self>) -> AnyElement {
        let state = self.state.clone();

        let key = id.unwrap_or(-1) as u64;
        let control = crate::rating_ui::control(key, value, move |rating, _, cx| {
            let Some(id) = id else { return };
            state
                .library
                .update(cx, |library, cx| library.rate(id, rating, cx));
        });
        div()
            .flex_none()
            .flex()
            .items_center()
            .when(id.is_none(), |d| d.opacity(0.4))
            .child(bar_control(control))
            .into_any_element()
    }
}

fn heart(
    marks: Marks,
    scale: f32,
    focus: &FocusHandle,
    press: Option<&PiecePress>,
    toggle: Option<impl Fn(&MouseDownEvent, &mut Window, &mut App) + 'static>,
) -> Div {
    let (glyph, lit) = marks.heart();
    let focus = focus.clone();
    let face = panel::Tip::keyed("favourite", tip_with(marks.heart_tip(), press)).apply(
        div()
            .flex_none()
            .size(palette::scaled_px(24.) * scale)
            .rounded(tokens::RADIUS)
            .flex()
            .items_center()
            .justify_center()
            .child(
                svg()
                    .path(glyph)
                    .size(palette::scaled_px(15.) * scale)
                    .text_color(if lit {
                        palette::accent()
                    } else {
                        palette::text_faint()
                    }),
            )
            // `bar_control` keeps the press from the panel, which would have taken focus on it.
            .on_mouse_down(MouseButton::Left, move |_, window, _| window.focus(&focus))
            .when(toggle.is_none(), |d| d.opacity(0.4))
            .when_some(toggle, |d, toggle| {
                d.cursor_pointer()
                    .hover(|d| d.bg(palette::bg_control_hover()))
                    .on_mouse_down(MouseButton::Left, toggle)
            }),
    );
    let face = match press {
        Some(press) => press.listen(face),
        None => face,
    };
    bar_control(face).flex_none()
}

impl Render for TrackInfoPanel {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        self.window = Some(window.window_handle());
        let chrome = self.config.chrome.clone();
        let focus = self.focus.clone();
        panel::themed_bar(&chrome, || self.body(window, cx).track_focus(&focus))
    }
}

impl TrackInfoPanel {
    fn output_chip(
        &self,
        ix: usize,
        live: bool,
        press: Option<&PiecePress>,
        cx: &App,
    ) -> Option<Stateful<Div>> {
        let status = self.state.player.read(cx).output_status()?;
        let negotiated = &status.negotiated;
        let exclusive = negotiated.mode == rox_playback::output::Mode::Exclusive;
        let resampling = status
            .source_rate
            .is_some_and(|source| source != negotiated.sample_rate);

        let (color, why): (Rgba, Option<SharedString>) = if let Some(reason) = &negotiated.fallback
        {
            (
                palette::tone_bad(),
                Some(rox_i18n::t!(
                    "track-info-output-fallback",
                    reason = reason.clone()
                )),
            )
        } else if resampling {
            let source = group_head::khz(status.source_rate.unwrap_or_default());
            let device = group_head::khz(negotiated.sample_rate);

            (
                palette::tone_warn(),
                Some(match (exclusive, live) {
                    (true, false) => rox_i18n::t!(
                        "track-info-output-resample-exclusive",
                        source = source,
                        device = device
                    ),
                    (false, false) => rox_i18n::t!(
                        "track-info-output-resample-mixer",
                        source = source,
                        device = device
                    ),
                    (true, true) => rox_i18n::t!(
                        "track-info-output-resample-exclusive-stream",
                        source = source,
                        device = device
                    ),
                    (false, true) => rox_i18n::t!(
                        "track-info-output-resample-mixer-stream",
                        source = source,
                        device = device
                    ),
                }),
            )
        } else {
            (palette::text_muted(), None)
        };

        let face = why.is_some() && !self.config.output_tint;
        // An element has one tip, so a chip with a reason to give says both.
        let tip = match (why, press.map(|press| press.tip.clone())) {
            (Some(why), Some(press)) => Some(format!("{why}\n{press}").into()),
            (why, press) => why.or(press),
        };
        let color = if self.config.output_tint {
            color
        } else {
            palette::text_muted()
        };

        let rate = group_head::khz(negotiated.sample_rate);
        let format = negotiated.format.to_string();
        let label = if exclusive {
            rox_i18n::t!("track-info-output-exclusive", rate = rate, format = format).to_string()
        } else {
            format!("{rate} {} {format}", rox_i18n::t!("unit-khz"))
        };
        Some(
            div()
                .id(("output-chip", ix))
                .flex_none()
                .flex()
                .flex_row()
                .items_center()
                .gap(tokens::SPACE_XS)
                .px(tokens::SPACE_SM)
                .rounded(tokens::RADIUS)
                .bg(palette::bg_control())
                .text_xs()
                .text_color(color)
                .child(label)
                .when(face, |d| {
                    d.child(svg().path(icons::ALERT).size_3().text_color(color))
                })
                .when_some(tip, |d, tip: SharedString| {
                    d.tooltip(move |_, cx| cx.new(|_| OutputTooltip(tip.clone())).into())
                })
                .map(|d| match press {
                    Some(press) => press.listen(d),
                    None => d,
                }),
        )
    }

    fn source_mark(&mut self, source: &SourceId) -> SourceMark {
        let generation = rox_services::plugins::generation();
        if let Some((held, at, mark)) = &self.source
            && held == source
            && *at == generation
        {
            return mark.clone();
        }

        let mark = SourceMark::resolve(source);
        self.source = Some((source.clone(), generation, mark.clone()));
        mark
    }

    fn body(&mut self, window: &mut Window, cx: &mut Context<Self>) -> Div {
        let items = self.config.items.clone();
        let align = self.config.align;
        let still = rox_core::settings::reduce_motion();
        let mode = if still {
            MarqueeMode::Off
        } else {
            self.config.marquee
        };
        let swap = self.config.swap;
        let scales = self.config.scales.clone();
        let speed = self.config.marquee_speed.clamp(
            MARQUEE_SPEED_MIN,
            settings_ui::ceiling(MARQUEE_SPEED_MIN, MARQUEE_SPEED_MAX),
        );
        let delay = self.config.marquee_delay.clamp(
            MARQUEE_DELAY_MIN,
            settings_ui::ceiling(MARQUEE_DELAY_MIN, MARQUEE_DELAY_MAX),
        );
        let dwell = self.config.swap_secs.clamp(
            SWAP_SECS_MIN,
            settings_ui::ceiling(SWAP_SECS_MIN, SWAP_SECS_MAX),
        );

        let (now, opening, active, ended, error, refusal, playing) = {
            let player = self.state.player.read(cx);
            (
                player.now_playing(),
                player.opening(),
                player.is_active(),
                player.queue_ended(),
                player.error(),
                player.play_error().and_then(|error| error.refusal.clone()),
                player.is_playing(),
            )
        };

        // A queue that ends on a refused track says why, not what played before it.
        let now = now.filter(|_| !(ended && refusal.is_some()));

        let shell = div()
            .relative()
            .size_full()
            .bg(palette::bg_root())
            .flex()
            .flex_col()
            .justify_center();

        let presses = Presses::on(&items, &self.config.piece_actions);

        let Some(now) = now else {
            self.reveal = None;
            let chip = items
                .contains(&InfoPiece::Output)
                .then(|| self.output_chip(0, false, presses.get(Some(InfoPiece::Output)), cx))
                .flatten();

            if error.is_none() && (opening.is_some() || (active && !ended)) {
                let line = self.opening_line(opening.as_ref(), cx);
                let since = match &mut self.opening {
                    Some(shown) => {
                        shown.line = line.clone();
                        shown.since
                    }

                    None => {
                        let since = Instant::now();
                        self.opening = Some(Opening {
                            since,
                            line: line.clone(),
                        });
                        since
                    }
                };

                let alpha = opening_alpha(since.elapsed(), still);
                if alpha == 0.0 {
                    self.wake_opening(since, cx);
                } else if alpha < 1.0 {
                    window.request_animation_frame();
                }

                return shell.child(
                    self.opening_row(line, alpha)
                        .when_some(chip, |d, chip| d.child(chip)),
                );
            }

            self.opening = None;

            if let (Some(line), Some(refusal)) = (error.clone(), refusal) {
                // Without the output chip: a narrow panel has room for one thing beside the text.
                return shell.child(self.refusal_row(&refusal, line, window, cx));
            }

            return shell.child(
                div()
                    .flex()
                    .items_center()
                    .gap(tokens::SPACE_SM)
                    .px(tokens::SPACE_MD)
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .flex()
                            .items_center()
                            .map(|d| justify(d, align))
                            .when_some(error, |d, line| {
                                d.child(
                                    div()
                                        .max_w_full()
                                        .truncate()
                                        .text_color(palette::text_muted())
                                        .child(line),
                                )
                            }),
                    )
                    .when_some(chip, |d, chip| d.child(chip)),
            );
        };

        if self.marquee_key.as_ref() != Some(&now.key) {
            self.marquee_key = Some(now.key.clone());
            self.reset_marquees();
        }

        if let Some(opening) = self.opening.take() {
            self.reveal = Some(Reveal {
                at: Instant::now(),
                line: opening.line,
                from: opening_alpha(opening.since.elapsed(), still),
            });
        }
        let reveal = self.reveal.as_ref().map(|reveal| {
            let t = rox_core::settings::motion_progress(reveal.at, tokens::EASE_SECS);
            let (track, line) = match reveal.from > 0.0 {
                true => reveal_alphas(t),

                // Opened inside the hold-back: no line to wait out.
                false => (smooth(t), 0.0),
            };
            (t, track, reveal.line.clone(), reveal.from * line)
        });
        match reveal {
            Some((t, ..)) if t < 1.0 => window.request_animation_frame(),
            _ => self.reveal = None,
        }
        let reveal = reveal.filter(|(t, ..)| *t < 1.0);

        let meta = self.meta_for(&now.key, cx);
        let rating_value = meta.map(|m| m.rating).unwrap_or(0);

        let tag_title = meta.map(|m| m.title.clone()).filter(|s| !s.is_empty());
        let title = meta.map(|m| m.title.clone()).unwrap_or_default();
        let title = if title.is_empty() {
            now.path()
                .and_then(|path| path.file_stem())
                .map(|s| s.to_string_lossy().into_owned())
                .unwrap_or_else(|| now.key.path.display().to_string())
        } else {
            title
        };
        let mut texts = PieceTexts {
            trackno: meta
                .map(|m| m.track_no)
                .filter(|no| *no > 0)
                .map(|no| format!("{}.", fmt_track_no(no))),
            title: Some(title),
            duration: now.duration_secs.map(|d| format!("({})", fmt_time(d))),
            artist: meta.map(|m| m.artist.clone()).filter(|s| !s.is_empty()),
            album: meta.map(|m| m.album.clone()).filter(|s| !s.is_empty()),
            year: meta
                .map(|m| m.year)
                .filter(|y| *y != 0)
                .map(|y| y.to_string()),
            genre: meta.map(|m| m.genre.clone()).filter(|s| !s.is_empty()),
            quality: meta
                .map(|m| {
                    group_head::quality(
                        Some(m.codec.as_str()).filter(|c| !c.is_empty()),
                        m.bitrate_kbps,
                        m.bitrate_kbps,
                        m.bit_depth,
                        m.sample_rate_hz,
                    )
                })
                .filter(|s| !s.is_empty()),
            next: None,
            queued: None,
            artist_scrobbles: None,
            track_scrobbles: None,
        };

        let wants_artist = items
            .iter()
            .any(|i| matches!(i, InfoPiece::ArtistScrobbles(_)));
        let wants_track = items
            .iter()
            .any(|i| matches!(i, InfoPiece::TrackScrobbles(_)));
        let username = self.state.scrobbler.read(cx).username().to_string();
        if (wants_artist || wants_track)
            && !username.is_empty()
            && let Some(artist) = texts.artist.clone()
        {
            let counts = self.scrobbles_for(
                ScrobbleAsk {
                    username,
                    artist: first_name(&artist).to_string(),
                    title: tag_title.filter(|_| wants_track),
                    artist_count: wants_artist,
                },
                cx,
            );
            let spell = |n: u64| rox_i18n::format::format_int(n as i64);
            texts.artist_scrobbles = counts.artist.map(|n| CountText {
                line: rox_i18n::t!("track-info-artist-scrobbles", count = spell(n)).to_string(),
                count: spell(n),
            });
            texts.track_scrobbles = counts.track.map(|n| CountText {
                line: rox_i18n::t!("track-info-track-scrobbles", count = spell(n)).to_string(),
                count: spell(n),
            });
        }
        if items
            .iter()
            .any(|i| matches!(i, InfoPiece::Next | InfoPiece::Queued))
        {
            let (count, next) = self.queue_info(cx);
            texts.next = next.map(|line| rox_i18n::t!("track-info-next", line = line).to_string());
            texts.queued = (count > 0)
                .then(|| rox_i18n::t!("track-info-queued-count", count = count as u64).to_string());
        }

        let thumb: Option<Thumb> = items.contains(&InfoPiece::Art).then(|| match now.path() {
            Some(path) => {
                let path = path.to_path_buf();
                self.state
                    .thumbs
                    .update(cx, |thumbs, cx| thumbs.get(&path, cx))
            }

            None => match self.state.now_art.read(cx).live_art() {
                Some(image) => Thumb::Ready(image),
                None => Thumb::Missing,
            },
        });

        let chips: Vec<Option<Stateful<Div>>> = (0..items
            .iter()
            .filter(|i| matches!(i, InfoPiece::Output))
            .count())
            .map(|ix| self.output_chip(ix, now.live, presses.get(Some(InfoPiece::Output)), cx))
            .collect();

        let source = self.source_mark(&now.key.source);
        let lead = match (items.contains(&InfoPiece::Source), texts.album.is_some()) {
            (true, _) => InfoPiece::Source,

            (false, true) => InfoPiece::Album,

            (false, false) => InfoPiece::Title,
        };
        let glyph = source.glyph.is_some().then_some(lead);

        let mut plans: Vec<(usize, Vec<RowBit>)> = editor_rows(&items)
            .iter()
            .enumerate()
            .filter(|(_, row)| !row.is_empty())
            .map(|(ix, row)| (ix, row_bits(row, &texts, glyph)))
            .collect();

        if ended && let Some((_, bits)) = plans.first_mut() {
            let note = Segment {
                muted: true,
                parts: vec![(None, rox_i18n::t!("track-info-queue-finished").to_string())],
            };
            match bits.last_mut() {
                Some(RowBit::Run(run)) => run.push(note),
                _ => bits.push(RowBit::Run(vec![note])),
            }
        }

        let mut row_runs: Vec<std::ops::Range<usize>> = Vec::with_capacity(plans.len());
        let mut runs = 0usize;
        for (_, bits) in &plans {
            let n = bits.iter().filter(|b| matches!(b, RowBit::Run(_))).count();
            row_runs.push(runs..runs + n);
            runs += n;
        }
        if self.marquees.len() != runs {
            self.marquees.resize_with(runs, MarqueeScroll::new);
        }

        let cycling = swap && plans.len() > 1;
        let mut held = Motion::Still;
        let (active, cycle_fade) = if cycling && still {
            let (ix, wait) = self
                .cycle
                .hold(dwell + SWAP_FADE_SECS * 2.0, row_runs.len());
            held = Motion::Resting(wait);
            (ix, 1.0)
        } else if cycling {
            self.advance_cycle(mode, dwell, &row_runs, window)
        } else {
            (0, 1.0)
        };

        let mut hearts: Vec<AnyElement> = Vec::new();
        if items.contains(&InfoPiece::Favourite) {
            let marks = self.favourite_for(&now.key, cx);
            let heart_scales: Vec<f32> = plans
                .iter()
                .flat_map(|(scale_ix, bits)| {
                    let scale = scales.get(*scale_ix).copied().unwrap_or(1.0).clamp(
                        ROW_SCALE_MIN,
                        settings_ui::ceiling(ROW_SCALE_MIN, ROW_SCALE_MAX),
                    );
                    bits.iter()
                        .filter(|bit| matches!(bit, RowBit::Fixed(InfoPiece::Favourite)))
                        .map(move |_| scale)
                        .collect::<Vec<_>>()
                })
                .collect();
            hearts = heart_scales
                .into_iter()
                .map(|scale| {
                    let press = presses.get(Some(InfoPiece::Favourite));
                    self.favourite_heart(marks, scale, press, cx)
                })
                .collect();
        }
        let mut heart_iter = hearts.into_iter();

        let mut stars: Vec<AnyElement> = Vec::new();
        if items.contains(&InfoPiece::Rating) {
            let rating_id = self.favourite_for(&now.key, cx).id;
            let count = plans
                .iter()
                .flat_map(|(_, bits)| bits.iter())
                .filter(|bit| matches!(bit, RowBit::Fixed(InfoPiece::Rating)))
                .count();
            stars = (0..count)
                .map(|_| self.rating_stars(rating_id, rating_value, cx))
                .collect();
        }
        let mut star_iter = stars.into_iter();

        let entity_id = cx.entity_id();
        let mut chip_iter = chips.into_iter();
        let mut run_ix = 0usize;
        let mut motion = held;
        let mut rows: Vec<Div> = Vec::new();
        for (row_ord, (scale_ix, bits)) in plans.into_iter().enumerate() {
            if cycling && row_ord != active {
                for bit in bits {
                    match bit {
                        RowBit::Run(_) => run_ix += 1,
                        RowBit::Fixed(InfoPiece::Output) => {
                            chip_iter.next();
                        }
                        RowBit::Fixed(InfoPiece::Favourite) => {
                            heart_iter.next();
                        }
                        RowBit::Fixed(InfoPiece::Rating) => {
                            star_iter.next();
                        }
                        RowBit::Fixed(_) | RowBit::Glyph | RowBit::Badge(..) => {}
                    }
                }
                continue;
            }
            let scale = scales.get(scale_ix).copied().unwrap_or(1.0).clamp(
                ROW_SCALE_MIN,
                settings_ui::ceiling(ROW_SCALE_MIN, ROW_SCALE_MAX),
            );
            let mut row = div()
                .flex_none()
                .w_full()
                .flex()
                .items_center()
                .map(|d| justify(d, align))
                .gap(tokens::SPACE_SM)
                .px(tokens::SPACE_MD);

            if (scale - 1.0).abs() > 0.001 {
                row = row.text_size(rems(scale));
            }

            let fade = cycle_fade * reveal.as_ref().map_or(1.0, |(_, track, ..)| *track);
            if fade < 1.0 {
                row = row.opacity(fade);
            }
            for bit in bits {
                match bit {
                    RowBit::Run(segments) => {
                        let marquee = &mut self.marquees[run_ix];
                        run_ix += 1;

                        marquee.delay = delay;

                        marquee.cycling = cycling;
                        row = row.child(match mode {
                            MarqueeMode::Off => {
                                run_line(&segments, &presses, run_ix).into_any_element()
                            }
                            MarqueeMode::Scroll | MarqueeMode::Loop => {
                                let (line, needs) = marquee_line(
                                    marquee, mode, speed, playing, &segments, &presses, run_ix,
                                    entity_id,
                                );
                                motion = motion.and(needs);
                                line.into_any_element()
                            }
                        });
                    }
                    RowBit::Fixed(InfoPiece::Output) => {
                        if let Some(Some(chip)) = chip_iter.next() {
                            row = row.child(chip);
                        }
                    }
                    RowBit::Fixed(InfoPiece::Favourite) => {
                        if let Some(heart) = heart_iter.next() {
                            row = row.child(heart);
                        }
                    }
                    RowBit::Fixed(InfoPiece::Rating) => {
                        if let Some(control) = star_iter.next() {
                            let control = div().flex_none().child(control);
                            row = row.child(presses.over(
                                InfoPiece::Rating,
                                ("rating", scale_ix),
                                control,
                            ));
                        }
                    }
                    RowBit::Fixed(InfoPiece::Art) => {
                        if let Some(thumb) = thumb.clone() {
                            let side = palette::scaled_px(20.) * scale;

                            let empty_glyph = match now.live {
                                true => icons::RADIO,
                                false => icons::MUSIC,
                            };
                            let art = div().flex_none().w(side).h(side).child(match thumb {
                                Thumb::Ready(_) => group_head::art_content(
                                    thumb,
                                    f32::from(tokens::RADIUS),
                                    12.,
                                    false,
                                ),
                                _ => empty_cover(empty_glyph, 12. * scale),
                            });
                            row = row.child(presses.over(InfoPiece::Art, ("art", scale_ix), art));
                        }
                    }
                    RowBit::Fixed(InfoPiece::Spacer(length)) => {
                        row = row.child(panel::spacer(length));
                    }
                    RowBit::Fixed(InfoPiece::Divider(style)) => {
                        row = row.child(panel::divider(style, panel::bar_height(scale)));
                    }
                    RowBit::Glyph => {
                        let badge = source.badge(palette::scaled_px(13.) * scale);
                        let press = presses.get(Some(InfoPiece::Source));
                        row = row.children(badge.map(|badge| match press {
                            Some(press) => press.listen(badge),
                            None => badge,
                        }));
                    }
                    RowBit::Badge(piece, count) => {
                        let id = match piece {
                            InfoPiece::ArtistScrobbles(_) => "artist-badge",
                            _ => "track-badge",
                        };
                        let badge = scrobble_badge(piece, count);
                        row = row.child(presses.over(piece, (id, scale_ix), badge));
                    }
                    RowBit::Fixed(_) => {}
                }
            }
            rows.push(row);
        }
        self.schedule_marquees(motion, window, cx);
        let leaving = reveal
            .filter(|(.., alpha)| *alpha > 0.0)
            .map(|(_, _, line, alpha)| {
                div()
                    .absolute()
                    .inset_0()
                    .flex()
                    .flex_col()
                    .justify_center()
                    .child(self.opening_row(line, alpha))
            });
        shell.children(rows).children(leaving)
    }

    /// What a source said in place of a track, with a button for what to do about it. A bar holds
    /// both in one row. A panel with the height for it puts the button under the text.
    fn refusal_row(
        &self,
        refusal: &Refusal,
        full: SharedString,
        window: &Window,
        cx: &Context<Self>,
    ) -> Div {
        let align = self.config.align;
        let room = self.refusal_room.get();
        let lines = refusal_lines(room, palette::scaled_px(1.).into());

        let mut short = refusal.short();
        if let Some(lines) = lines {
            let theme = &self.config.chrome.theme;
            let style = window.text_style();

            let mut font = style.font();
            if let Some(family) = &theme.font {
                font.family = family.clone().into();
            }
            let case = theme
                .letter_case
                .map_or(style.text_case, |case| case.text_case());
            short = case.apply(&short).into_owned().into();

            // Kerning can shape a line slightly wider than the wrapper's sum.
            let width = room.width - tokens::SPACE_MD * 2. - tokens::SPACE_XS;
            let size = style.font_size.to_pixels(window.rem_size());
            short = cut_to_lines(short, lines, width, font, size, window);
        }

        let held = self.refusal_room.clone();
        let entity_id = cx.entity_id();
        let probe = canvas(
            move |bounds, window, _| {
                if held.replace(bounds.size) != bounds.size {
                    window.on_next_frame(move |_, cx| cx.notify(entity_id));
                }
            },
            |_, _, _, _| {},
        )
        .absolute()
        .inset_0();

        div()
            .size_full()
            .flex()
            .items_center()
            .gap(tokens::SPACE_SM)
            .px(tokens::SPACE_MD)
            .child(probe)
            .child(refusal_face(refusal, short, full, lines, align))
    }

    /// Names the track being opened when the library or its file knows it.
    fn opening_line(&mut self, key: Option<&TrackKey>, cx: &App) -> SharedString {
        let Some(key) = key else {
            return rox_i18n::t!("transport-opening-track");
        };

        if key.origin() == Origin::Radio {
            return rox_i18n::t!("transport-live-opening");
        }

        let title = self
            .meta_for(key, cx)
            .map(|meta| meta.title.clone())
            .filter(|title| !title.is_empty())
            .or_else(|| {
                key.is_local()
                    .then(|| key.path.file_stem())
                    .flatten()
                    .map(|stem| stem.to_string_lossy().into_owned())
            });

        match title {
            Some(title) => rox_i18n::t!("track-info-opening", title = title),
            None => rox_i18n::t!("transport-opening-track"),
        }
    }

    /// Sits where the first row will, at its size, so the track takes its place without a jump.
    fn opening_row(&self, line: SharedString, alpha: f32) -> Div {
        let first = editor_rows(&self.config.items)
            .iter()
            .position(|row| !row.is_empty())
            .unwrap_or(0);
        let scale = self.config.scales.get(first).copied().unwrap_or(1.0).clamp(
            ROW_SCALE_MIN,
            settings_ui::ceiling(ROW_SCALE_MIN, ROW_SCALE_MAX),
        );

        div()
            .flex_none()
            .w_full()
            .flex()
            .items_center()
            .map(|d| justify(d, self.config.align))
            .gap(tokens::SPACE_SM)
            .px(tokens::SPACE_MD)
            .when((scale - 1.0).abs() > 0.001, |d| d.text_size(rems(scale)))
            .when(alpha < 1.0, |d| d.opacity(alpha))
            .child(
                Spinner::new()
                    .with_size(Size::Size(palette::scaled_px(13.) * scale))
                    .color(palette::accent().into()),
            )
            .child(
                div()
                    .min_w_0()
                    .truncate()
                    .text_color(palette::text_muted())
                    .child(line),
            )
    }

    fn wake_opening(&mut self, since: Instant, cx: &mut Context<Self>) {
        let due = HOLD_BACK.saturating_sub(since.elapsed());
        self.opening_wake = Some(cx.spawn(async move |this, cx| {
            cx.background_executor().timer(due).await;
            this.update(cx, |_, cx| cx.notify()).ok();
        }));
    }

    fn schedule_marquees(&mut self, motion: Motion, window: &mut Window, cx: &mut Context<Self>) {
        self.rest_wake = match motion {
            Motion::Crawling => {
                window.request_animation_frame();
                None
            }
            Motion::Resting(secs) => {
                let due = Duration::from_secs_f32(secs.max(0.0));
                Some(cx.spawn(async move |this, cx| {
                    cx.background_executor().timer(due).await;
                    this.update(cx, |_, cx| cx.notify()).ok();
                }))
            }
            Motion::Still => None,
        };
    }
}

fn empty_cover(glyph: &'static str, icon_px: f32) -> AnyElement {
    div()
        .size_full()
        .flex()
        .items_center()
        .justify_center()
        .child(
            svg()
                .path(glyph)
                .size(px(icon_px))
                .text_color(palette::text_faint()),
        )
        .into_any_element()
}

fn scrobble_badge(piece: InfoPiece, count: String) -> Div {
    let artist = matches!(piece, InfoPiece::ArtistScrobbles(_));
    let style = piece.scrobble_style().unwrap_or_default();
    let (icon, word) = match (style, artist) {
        (ScrobbleStyle::LabelledBadge, true) => (
            icons::ACTIVITY,
            Some(rox_i18n::t!("track-info-badge-artist")),
        ),
        (ScrobbleStyle::LabelledBadge, false) => (
            icons::ACTIVITY,
            Some(rox_i18n::t!("track-info-badge-track")),
        ),
        (_, true) => (icons::USER, None),
        (_, false) => (icons::HASH, None),
    };

    div()
        .flex_none()
        .flex()
        .flex_row()
        .items_center()
        .gap(tokens::SPACE_XS)
        .px(tokens::SPACE_SM)
        .rounded(tokens::RADIUS)
        .bg(palette::bg_control())
        .text_xs()
        .text_color(palette::text_muted())
        .child(svg().path(icon).size_3().text_color(palette::text_muted()))
        .when_some(word, |d, word| d.child(word))
        .child(div().text_color(palette::text()).child(count))
}

/// The press of each piece that has an action.
#[derive(Default)]
struct Presses(Vec<(&'static str, PiecePress)>);

impl Presses {
    fn on(items: &[InfoPiece], actions: &PieceActions) -> Self {
        let mut presses: Vec<(&'static str, PiecePress)> = Vec::new();
        for slot in items.iter().filter_map(|piece| piece.action_slot()) {
            if presses.iter().any(|(held, _)| *held == slot.name) {
                continue;
            }
            if let Some(press) = actions.press(slot) {
                presses.push((slot.name, press));
            }
        }

        Presses(presses)
    }

    fn get(&self, piece: Option<InfoPiece>) -> Option<&PiecePress> {
        let name = piece?.action_slot()?.name;
        self.0
            .iter()
            .find(|(held, _)| *held == name)
            .map(|(_, press)| press)
    }

    fn over(&self, piece: InfoPiece, id: impl Into<ElementId>, face: Div) -> AnyElement {
        match self.get(Some(piece)) {
            Some(press) => press.apply(id, face),
            None => face.into_any_element(),
        }
    }
}

/// How much sooner a piece gives up its room than the one before it, so a segment that's cut
/// short loses its end, as one text would.
const CUT_FROM_END: f32 = 1000.;

/// A segment is one text until a piece in it has an action. Then each piece draws its own, for
/// the press and the tip.
fn segment_parts(segment: &Segment, presses: &Presses, id: &str) -> Option<Vec<AnyElement>> {
    segment
        .parts
        .iter()
        .find_map(|(piece, _)| presses.get(*piece))?;

    let mut parts = Vec::with_capacity(segment.parts.len() * 2);
    for (ix, (piece, text)) in segment.parts.iter().enumerate() {
        if ix > 0 {
            let joint = div().flex_none().whitespace_nowrap().child(segment.joint());
            parts.push(joint.into_any_element());
        }

        let mut part = div()
            .min_w_0()
            .truncate()
            .child(SharedString::from(text.clone()));
        part.style().flex_shrink = Some(CUT_FROM_END.powi(ix.min(8) as i32));

        parts.push(match presses.get(*piece) {
            Some(press) => press.apply(SharedString::from(format!("{id}-{ix}")), part),
            None => part.into_any_element(),
        });
    }

    Some(parts)
}

fn run_line(segments: &[Segment], presses: &Presses, run_ix: usize) -> Div {
    div()
        .flex()
        .min_w_0()
        .items_center()
        .gap(tokens::SPACE_SM)
        .children(segments.iter().enumerate().map(|(ix, segment)| {
            let face = match segment.muted {
                true => div().min_w_0().text_color(palette::text_muted()),
                false => div().flex_shrink_0().max_w_full(),
            };

            match segment_parts(segment, presses, &format!("piece-{run_ix}-{ix}")) {
                Some(parts) => face.flex().overflow_hidden().children(parts),
                None => face.truncate().child(SharedString::from(segment.text())),
            }
        }))
}

/// `copy` tells a looping line's two copies apart.
fn run_row(segments: &[Segment], presses: &Presses, run_ix: usize, copy: usize) -> Div {
    div()
        .flex()
        .flex_none()
        .items_center()
        .gap(tokens::SPACE_SM)
        .whitespace_nowrap()
        .children(segments.iter().enumerate().map(|(ix, segment)| {
            let face = div().when(segment.muted, |d| d.text_color(palette::text_muted()));

            match segment_parts(segment, presses, &format!("piece-{run_ix}-{copy}-{ix}")) {
                Some(parts) => face.flex().flex_none().children(parts),
                None => face.child(SharedString::from(segment.text())),
            }
        }))
}

#[allow(clippy::too_many_arguments)]
fn marquee_line(
    marquee: &mut MarqueeScroll,
    mode: MarqueeMode,
    speed: f32,
    playing: bool,
    segments: &[Segment],
    presses: &Presses,
    run_ix: usize,
    entity_id: EntityId,
) -> (Stateful<Div>, Motion) {
    let container = f32::from(marquee.handle.bounds().size.width);
    let overflow = f32::from(marquee.handle.max_offset().width);
    let (overflowing, motion) = match mode {
        MarqueeMode::Loop if marquee.looping => {
            let line = (overflow + container - MARQUEE_GAP) / 2.0;
            if line <= container + 0.5 {
                marquee.reset();
                (false, Motion::Still)
            } else if playing {
                marquee.advance_loop(line + MARQUEE_GAP, speed);
                (true, Motion::Crawling)
            } else {
                marquee.freeze();
                (true, Motion::Still)
            }
        }

        MarqueeMode::Loop if overflow > 0.0 => {
            marquee.looping = true;
            (true, Motion::Crawling)
        }
        MarqueeMode::Loop => (false, Motion::Still),
        _ => {
            marquee.looping = false;
            if overflow <= 0.0 {
                if marquee.offset != 0.0 {
                    marquee.reset();
                }
                (false, Motion::Still)
            } else if playing {
                marquee.advance(overflow, speed, marquee.cycling);
                (true, marquee.motion())
            } else {
                marquee.freeze();
                (true, Motion::Still)
            }
        }
    };
    marquee
        .handle
        .set_offset(point(px(-marquee.offset), px(0.)));

    let handle = marquee.handle.clone();
    let probe = canvas(
        |_, _, _| {},
        move |_, _, window, _| {
            if (handle.max_offset().width > px(0.)) != overflowing {
                window.on_next_frame(move |_, cx| cx.notify(entity_id));
            }
        },
    )
    .absolute()
    .inset_0();

    let content = if marquee.looping {
        div()
            .flex()
            .flex_none()
            .items_center()
            .gap(px(MARQUEE_GAP))
            .child(run_row(segments, presses, run_ix, 0))
            .child(run_row(segments, presses, run_ix, 1))
    } else {
        run_row(segments, presses, run_ix, 0)
    };

    // Lose min_w_0 or the max-content child row and there's no overflow to crawl.
    let line = div()
        .id(("track-marquee", run_ix))
        .flex()
        .min_w_0()
        .max_w_full()
        .overflow_x_scroll()
        .track_scroll(&marquee.handle)
        .child(content)
        .child(probe);
    (line, motion)
}

transport_panel!(
    TrackInfoPanel,
    "track info",
    rox_i18n::t!("panel-title-track-info"),
    min_w = 120.
);

#[cfg(test)]
mod tests;
