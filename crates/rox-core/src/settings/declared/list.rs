use std::sync::OnceLock;
use std::sync::atomic::{AtomicBool, AtomicU8, AtomicU32};

use gpui::App;
use rox_design::palette::{self, ArtTint, HighContrast, WindowBackground};
use rox_design::tokens;

use super::{Bounds, Choice, Count, Live, Range, Seed, Toggle};
use crate::settings::{
    AppearanceBundle, ChromeSide, ChromeStyle, DEFAULT_LEADING_ZERO, GroupingAdd, RESUME_MINUTES,
    RESUME_MINUTES_MAX, RESUME_MINUTES_MIN, RatingStyle, ReduceMotion, SearchTrack, SearchWhole,
    Settings, ShowIn, Theme, ToastPlace, UiScale, menu_states_moved, reduce_motion_choice,
    set_reduce_motion, set_theme, theme, visuals,
};

fn nothing(_: &mut App) {}

fn refresh(cx: &mut App) {
    cx.refresh_windows();
}

/// rox_dock's copies take no context.
macro_rules! dock {
    ($load:path, $store:path) => {
        Live::Elsewhere {
            load: $load,
            store: |on, _| $store(on),
        }
    };
}

// ── Look: carried by a workspace, seeded again when one applies ──

pub static SEAMS: Toggle<AppearanceBundle> = Toggle {
    name: "seams",
    label: "settings-appearance-panel-seams",
    search: &["divider", "gutter", "grid lines"],
    shape: (),
    get: |a| a.seams,
    put: |a, on| a.seams = on,
    live: dock!(rox_dock::resizable::seams, rox_dock::resizable::set_seams),
    after: refresh,
    socket: true,
    app: OnceLock::new(),
};

pub static ART_THEMING: Toggle<AppearanceBundle> = Toggle {
    name: "art_theming",
    label: "settings-appearance-song-theming",
    search: &["album art", "tint", "accent"],
    shape: (),
    get: |a| a.art_theming,
    put: |a, on| a.art_theming = on,
    live: Live::Elsewhere {
        load: palette::art_theming,
        store: palette::set_art_theming,
    },
    after: nothing,
    socket: true,
    app: OnceLock::new(),
};

/// Palette is the default, the first name.
pub static ART_TINT: Choice<AppearanceBundle, ArtTint> = Choice {
    name: "art_tint",
    label: "settings-appearance-song-tint",
    search: &["album art", "tint", "surfaces", "accent", "background"],
    shape: (),
    get: |a| a.art_tint,
    put: |a, tint| a.art_tint = tint,
    live: Live::Elsewhere {
        load: palette::art_tint,
        store: palette::set_art_tint,
    },
    after: nothing,
    socket: true,
    app: OnceLock::new(),
};

pub static WINDOW_BACKGROUND: Choice<AppearanceBundle, WindowBackground> = Choice {
    name: "window_background",
    label: "settings-appearance-window-background",
    search: &[
        "transparent",
        "see-through",
        "desktop",
        "glass",
        "blur",
        "frosted",
        "acrylic",
    ],
    shape: (),
    get: |a| a.window_background,
    put: |a, background| a.window_background = background,
    live: Live::Elsewhere {
        load: palette::window_background,
        store: palette::set_window_background,
    },
    after: nothing,
    socket: true,
    app: OnceLock::new(),
};

pub static RATING_STYLE: Choice<AppearanceBundle, RatingStyle> = Choice {
    name: "rating_style",
    label: "settings-playback-rating-scale",
    search: &["stars", "half", "numeric"],
    shape: (),
    get: |a| a.rating_style,
    put: |a, style| a.rating_style = style,
    live: Live::Own(AtomicU8::new(0)),
    after: refresh,
    socket: true,
    app: OnceLock::new(),
};

pub static RATING_DOTS: Toggle<AppearanceBundle> = Toggle {
    name: "rating_dots",
    label: "settings-playback-unrated-dots",
    search: &["stars", "empty"],
    shape: (),
    get: |a| a.rating_dots,
    put: |a, on| a.rating_dots = on,
    live: Live::Own(AtomicBool::new(false)),
    after: refresh,
    socket: true,
    app: OnceLock::new(),
};

pub static HIDE_MENUBAR: Toggle<AppearanceBundle> = Toggle {
    name: "hide_menubar",
    label: "settings-appearance-hide-menubar",
    search: &["menu bar", "toolbar", "alt"],
    shape: (),
    get: |a| a.hide_menubar,
    put: |a, on| a.hide_menubar = on,
    live: Live::Own(AtomicBool::new(false)),
    after: |cx| {
        menu_states_moved(cx);
        cx.refresh_windows();
    },
    socket: true,
    app: OnceLock::new(),
};

pub static OS_DECORATIONS: Toggle<AppearanceBundle> = Toggle {
    name: "os_decorations",
    label: "settings-appearance-os-decorations",
    search: &["title bar", "chrome", "frameless"],
    shape: (),
    get: |a| a.os_decorations,
    put: |a, on| a.os_decorations = on,
    live: Live::Own(AtomicBool::new(true)),
    after: nothing,
    socket: true,
    app: OnceLock::new(),
};

pub static WINDOW_ROUNDING: Range<AppearanceBundle> = Range {
    name: "window_rounding",
    label: "settings-appearance-window-rounding",
    search: &["corner radius", "rounded", "corners", "frameless"],
    shape: Bounds {
        min: 0.0,
        max: tokens::WINDOW_ROUNDING_MAX,
    },
    get: |a| a.window_rounding,
    put: |a, rounding| a.window_rounding = rounding,
    live: Live::Elsewhere {
        load: tokens::window_rounding,
        store: tokens::set_window_rounding,
    },
    after: nothing,
    socket: true,
    app: OnceLock::new(),
};

/// 100% is the default, the second name.
pub static DEFAULT_UI_SCALE: Choice<AppearanceBundle, UiScale> = Choice {
    name: "default_ui_scale",
    label: "settings-appearance-default-ui-scale",
    search: &["zoom", "size", "small", "large", "workspace"],
    shape: (),
    get: |a| a.default_ui_scale,
    put: |a, scale| a.default_ui_scale = scale,
    live: Live::Own(AtomicU8::new(1)),
    after: nothing,
    socket: true,
    app: OnceLock::new(),
};

/// Bottom right is the default, the last name.
pub static TOAST_PLACE: Choice<AppearanceBundle, ToastPlace> = Choice {
    name: "toast_place",
    label: "settings-appearance-toast-place",
    search: &["toast", "message", "popup", "notification", "corner"],
    shape: (),
    get: |a| a.toast_place,
    put: |a, place| a.toast_place = place,
    live: Live::Own(AtomicU8::new(5)),
    after: refresh,
    socket: true,
    app: OnceLock::new(),
};

pub static CHROME_STYLE: Choice<AppearanceBundle, ChromeStyle> = Choice {
    name: "chrome_style",
    label: "settings-appearance-chrome-style",
    search: &["title bar", "buttons", "close", "traffic lights"],
    shape: (),
    get: |a| a.chrome_style,
    put: |a, style| a.chrome_style = style,
    live: Live::Own(AtomicU8::new(0)),
    after: nothing,
    socket: true,
    app: OnceLock::new(),
};

/// Right is the default, the second name.
pub static CHROME_SIDE: Choice<AppearanceBundle, ChromeSide> = Choice {
    name: "chrome_side",
    label: "settings-appearance-chrome-side",
    search: &["title bar", "buttons", "align", "left", "right"],
    shape: (),
    get: |a| a.chrome_side,
    put: |a, side| a.chrome_side = side,
    live: Live::Own(AtomicU8::new(1)),
    after: nothing,
    socket: true,
    app: OnceLock::new(),
};

pub static RESIZE_BORDER: Toggle<AppearanceBundle> = Toggle {
    name: "resize_border",
    label: "settings-appearance-resize-border",
    search: &["border", "edge", "frame", "borderless"],
    shape: (),
    get: |a| a.resize_border,
    put: |a, on| a.resize_border = on,
    live: Live::Own(AtomicBool::new(true)),
    after: nothing,
    socket: false,
    app: OnceLock::new(),
};

pub static SEARCH_COVER: Toggle<AppearanceBundle> = Toggle {
    name: "quick_play.show_cover",
    label: "quick-play-cover",
    search: &["quick play", "search", "art", "thumbnail"],
    shape: (),
    get: |a| a.quick_play.show_cover,
    put: |a, on| a.quick_play.show_cover = on,
    live: Live::Own(AtomicBool::new(false)),
    after: refresh,
    socket: false,
    app: OnceLock::new(),
};

pub static SEARCH_SUBTITLE: Toggle<AppearanceBundle> = Toggle {
    name: "quick_play.show_subtitle",
    label: "quick-play-subtitle",
    search: &["quick play", "search", "artist", "album"],
    shape: (),
    get: |a| a.quick_play.show_subtitle,
    put: |a, on| a.quick_play.show_subtitle = on,
    live: Live::Own(AtomicBool::new(true)),
    after: refresh,
    socket: false,
    app: OnceLock::new(),
};

pub static SEARCH_DURATION: Toggle<AppearanceBundle> = Toggle {
    name: "quick_play.show_duration",
    label: "quick-play-duration",
    search: &["quick play", "search", "length", "time"],
    shape: (),
    get: |a| a.quick_play.show_duration,
    put: |a, on| a.quick_play.show_duration = on,
    live: Live::Own(AtomicBool::new(true)),
    after: refresh,
    socket: false,
    app: OnceLock::new(),
};

pub static SEARCH_COMFORTABLE: Toggle<AppearanceBundle> = Toggle {
    name: "quick_play.comfortable",
    label: "quick-play-comfortable-rows",
    search: &["quick play", "search", "height", "density"],
    shape: (),
    get: |a| a.quick_play.comfortable,
    put: |a, on| a.quick_play.comfortable = on,
    live: Live::Own(AtomicBool::new(false)),
    after: refresh,
    socket: false,
    app: OnceLock::new(),
};

pub static SEARCH_TERMS: Toggle<AppearanceBundle> = Toggle {
    name: "quick_play.show_terms",
    label: "quick-play-terms",
    search: &["quick play", "search", "hints", "fields", "syntax"],
    shape: (),
    get: |a| a.quick_play.show_terms,
    put: |a, on| a.quick_play.show_terms = on,
    live: Live::Own(AtomicBool::new(true)),
    after: refresh,
    socket: false,
    app: OnceLock::new(),
};

/// In seed order.
pub static LOOK: &[&dyn Seed<AppearanceBundle>] = &[
    &SEAMS,
    &ART_THEMING,
    &ART_TINT,
    &WINDOW_BACKGROUND,
    &RATING_STYLE,
    &RATING_DOTS,
    &HIDE_MENUBAR,
    &OS_DECORATIONS,
    &WINDOW_ROUNDING,
    &TOAST_PLACE,
    &DEFAULT_UI_SCALE,
    &CHROME_STYLE,
    &CHROME_SIDE,
    &RESIZE_BORDER,
    &SEARCH_COVER,
    &SEARCH_SUBTITLE,
    &SEARCH_DURATION,
    &SEARCH_COMFORTABLE,
    &SEARCH_TERMS,
];

// ── Early: core settings seeded ahead of the palette setters ──

pub static THEME: Choice<Settings, Theme> = Choice {
    name: "theme",
    label: "settings-appearance-theme",
    search: &["dark", "light", "mode", "appearance"],
    shape: (),
    get: |s| s.theme,
    put: |s, theme| s.theme = theme,
    live: Live::Elsewhere {
        load: theme,
        store: set_theme,
    },
    after: nothing,
    socket: true,
    app: OnceLock::new(),
};

pub static REDUCE_MOTION: Choice<Settings, ReduceMotion> = Choice {
    name: "reduce_motion",
    label: "settings-appearance-reduce-motion",
    search: &["animation", "motion", "accessibility", "still"],
    shape: (),
    get: |s| s.reduce_motion,
    put: |s, choice| s.reduce_motion = choice,
    live: Live::Elsewhere {
        load: reduce_motion_choice,
        store: set_reduce_motion,
    },
    after: nothing,
    socket: true,
    app: OnceLock::new(),
};

pub static HIGH_CONTRAST: Choice<Settings, HighContrast> = Choice {
    name: "high_contrast",
    label: "settings-appearance-high-contrast",
    search: &[
        "contrast",
        "accessibility",
        "outline",
        "border",
        "buttons",
        "sliders",
    ],
    shape: (),
    get: |s| s.high_contrast,
    put: |s, choice| s.high_contrast = choice,
    live: Live::Elsewhere {
        load: palette::high_contrast,
        store: palette::set_high_contrast,
    },
    after: nothing,
    socket: true,
    app: OnceLock::new(),
};

/// In seed order. Theme's switch ease reads reduce_motion, which it always ran ahead of.
pub static EARLY: &[&dyn Seed<Settings>] = &[&THEME, &REDUCE_MOTION, &HIGH_CONTRAST];

// ── Core: the settings file ──

pub static APP_FONT_SIZE: Range<Settings> = Range {
    name: "app_font_size",
    label: "settings-appearance-font-size",
    search: &["text size", "scale", "zoom"],
    shape: Bounds {
        min: palette::FONT_SIZE_MIN,
        max: palette::FONT_SIZE_MAX,
    },
    get: |s| s.app_font_size,
    put: |s, size| s.app_font_size = size,
    live: Live::Elsewhere {
        load: palette::app_font_size,
        store: palette::set_app_font_size,
    },
    after: nothing,
    socket: true,
    app: OnceLock::new(),
};

pub static UI_SCALE: Choice<Settings, Option<UiScale>> = Choice {
    name: "ui_scale",
    label: "settings-appearance-ui-scale",
    search: &["zoom", "double size", "small", "large", "dpi", "scaling"],
    shape: (),
    get: |s| s.ui_scale,
    put: |s, scale| s.ui_scale = scale,
    live: Live::Own(AtomicU8::new(0)),
    after: nothing,
    socket: true,
    app: OnceLock::new(),
};

pub static WORKSPACE_ICONS: Toggle<Settings> = Toggle {
    name: "workspace_icons",
    label: "settings-appearance-workspace-icons",
    search: &["icon", "symbol", "skin", "replace", "workspace"],
    shape: (),
    get: |s| s.workspace_icons,
    put: |s, on| s.workspace_icons = on,
    live: Live::Elsewhere {
        load: rox_design::assets::workspace_icons,
        store: rox_design::assets::set_workspace_icons,
    },
    after: refresh,
    socket: true,
    app: OnceLock::new(),
};

pub static FOLD_CASE: Toggle<Settings> = Toggle {
    name: "fold_case",
    label: "settings-library-merge-case",
    search: &["fold", "duplicates", "capitalization"],
    shape: (),
    get: |s| s.fold_case,
    put: |s, on| s.fold_case = on,
    live: Live::Own(AtomicBool::new(false)),
    after: nothing,
    socket: false,
    app: OnceLock::new(),
};

pub static NAMELESS_LAST: Toggle<Settings> = Toggle {
    name: "nameless_last",
    label: "settings-library-nameless-last",
    search: &["unknown", "untitled", "blank", "sort", "order"],
    shape: (),
    get: |s| s.nameless_last,
    put: |s, on| s.nameless_last = on,
    live: Live::Own(AtomicBool::new(false)),
    after: nothing,
    socket: false,
    app: OnceLock::new(),
};

pub static SPLIT_GENRE_COMPOUNDS: Toggle<Settings> = Toggle {
    name: "split_genre_compounds",
    label: "settings-library-split-genres",
    search: &["separator", "multi-genre"],
    shape: (),
    get: |s| s.split_genre_compounds,
    put: |s, on| s.split_genre_compounds = on,
    live: Live::Lent(OnceLock::new()),
    after: nothing,
    socket: false,
    app: OnceLock::new(),
};

pub static BREAK_HARD_LINKS: Toggle<Settings> = Toggle {
    name: "break_hard_links",
    label: "settings-library-break-hard-links",
    search: &["hard link", "link", "inode", "copy", "refused", "save"],
    shape: (),
    get: |s| s.break_hard_links,
    put: |s, on| s.break_hard_links = on,
    live: Live::Lent(OnceLock::new()),
    after: nothing,
    socket: false,
    app: OnceLock::new(),
};

pub static SHOW_READINGS: Toggle<Settings> = Toggle {
    name: "show_readings",
    label: "settings-show-readings",
    search: &["romaji", "reading", "pronunciation", "sort name"],
    shape: (),
    get: |s| s.show_readings,
    put: |s, on| s.show_readings = on,
    live: Live::Own(AtomicBool::new(true)),
    after: refresh,
    socket: true,
    app: OnceLock::new(),
};

pub static LEADING_ZERO: Toggle<Settings> = Toggle {
    name: "leading_zero",
    label: "settings-track-leading-zero",
    search: &["track number", "zero", "padding", "01", "digits"],
    shape: (),
    get: |s| s.leading_zero,
    put: |s, on| s.leading_zero = on,
    live: Live::Own(AtomicBool::new(DEFAULT_LEADING_ZERO)),
    after: |cx| {
        for window in cx.windows() {
            window.update(cx, |_, window, _| window.refresh()).ok();
        }
    },
    socket: false,
    app: OnceLock::new(),
};

pub static QUIT_TO_TRAY: Toggle<Settings> = Toggle {
    name: "quit_to_tray",
    label: "settings-application-remain-in-tray",
    search: &["quit", "minimize", "background"],
    shape: (),
    get: |s| s.quit_to_tray,
    put: |s, on| s.quit_to_tray = on,
    live: Live::Own(AtomicBool::new(false)),
    after: menu_states_moved,
    socket: true,
    app: OnceLock::new(),
};

pub static REFRESH_SHIPPED_WORKSPACES: Toggle<Settings> = Toggle {
    name: "refresh_shipped",
    label: "settings-application-refresh-shipped-workspaces",
    search: &[
        "workspace",
        "layout",
        "update",
        "upgrade",
        "shipped",
        "cinema",
    ],
    shape: (),
    get: |s| s.refresh_shipped,
    put: |s, on| s.refresh_shipped = on,
    live: Live::Own(AtomicBool::new(true)),
    after: nothing,
    socket: true,
    app: OnceLock::new(),
};

/// Off the socket: the switch `rox ctl` asks about is for a person to flip.
pub static CTL_ENABLED: Toggle<Settings> = Toggle {
    name: "ctl_enabled",
    label: "settings-application-enable-ctl",
    search: &[
        "ctl",
        "roxctl",
        "command line",
        "terminal",
        "cli",
        "developer",
    ],
    shape: (),
    get: |s| s.ctl_enabled,
    put: |s, on| s.ctl_enabled = on,
    live: Live::Own(AtomicBool::new(cfg!(debug_assertions))),
    after: nothing,
    socket: false,
    app: OnceLock::new(),
};

pub static TRACK_NOTIFICATIONS: Toggle<Settings> = Toggle {
    name: "track_notifications",
    label: "settings-application-track-notifications",
    search: &[
        "notification",
        "notify",
        "popup",
        "now playing",
        "track change",
    ],
    shape: (),
    get: |s| s.track_notifications,
    put: |s, on| s.track_notifications = on,
    live: Live::Own(AtomicBool::new(false)),
    after: nothing,
    socket: true,
    app: OnceLock::new(),
};

pub static RESUME_LONG_TRACKS: Toggle<Settings> = Toggle {
    name: "resume_long_tracks",
    label: "settings-playback-resume-long",
    search: &[
        "resume",
        "position",
        "remember",
        "mix",
        "podcast",
        "audiobook",
        "long",
    ],
    shape: (),
    get: |s| s.resume_long_tracks,
    put: |s, on| s.resume_long_tracks = on,
    live: Live::Own(AtomicBool::new(true)),
    after: nothing,
    socket: true,
    app: OnceLock::new(),
};

pub static RESUME_MIN_MINUTES: Count<Settings> = Count {
    name: "resume_min_minutes",
    label: "settings-playback-resume-minutes",
    search: &[
        "resume", "position", "remember", "long", "minutes", "length",
    ],
    shape: Bounds {
        min: RESUME_MINUTES_MIN as f32,
        max: RESUME_MINUTES_MAX as f32,
    },
    get: |s| s.resume_min_minutes,
    put: |s, minutes| s.resume_min_minutes = minutes,
    live: Live::Own(AtomicU32::new(RESUME_MINUTES)),
    after: nothing,
    socket: true,
    app: OnceLock::new(),
};

pub static VOLUME_BOOST: Toggle<Settings> = Toggle {
    name: "volume_boost",
    label: "settings-audio-volume-boost",
    search: &["volume", "boost", "louder", "gain", "200"],
    shape: (),
    get: |s| s.volume_boost,
    put: |s, on| s.volume_boost = on,
    live: Live::Own(AtomicBool::new(false)),
    after: refresh,
    socket: true,
    app: OnceLock::new(),
};

pub static DESIGN_MODE: Toggle<Settings> = Toggle {
    name: "design_mode",
    label: "settings-appearance-design-mode",
    search: &["edit", "layout", "rearrange", "lock"],
    shape: (),
    get: |s| s.design_mode,
    put: |s, on| s.design_mode = on,
    live: dock!(rox_dock::design_mode, rox_dock::set_design_mode),
    // As an effect: the window the toggle came from is mid-update, so its handle can't be reached.
    after: |cx| {
        cx.refresh_windows();
        menu_states_moved(cx);
    },
    socket: true,
    app: OnceLock::new(),
};

pub static RESIZE_LOCK: Toggle<Settings> = Toggle {
    name: "resize_lock",
    label: "settings-application-lock-panel-resize",
    search: &["resize", "lock", "design", "drag", "seam"],
    shape: (),
    get: |s| s.resize_lock,
    put: |s, on| s.resize_lock = on,
    live: dock!(rox_dock::resize_lock, rox_dock::set_resize_lock),
    after: refresh,
    socket: true,
    app: OnceLock::new(),
};

/// No row: a panel drop or the design notice's close button sets it.
pub static PANEL_DRAGGED: Toggle<Settings> = Toggle {
    name: "panel_dragged",
    label: "",
    search: &[],
    shape: (),
    get: |s| s.panel_dragged,
    put: |s, on| s.panel_dragged = on,
    live: Live::Own(AtomicBool::new(false)),
    // Every window, so the hint goes from each workspace at once.
    after: refresh,
    socket: false,
    app: OnceLock::new(),
};

pub static LIMIT_FRAME_RATE: Toggle<Settings> = Toggle {
    name: "limit_frame_rate",
    label: "settings-visuals-max-fps",
    search: &[
        "fps",
        "frame rate",
        "frames",
        "performance",
        "battery",
        "cap",
    ],
    shape: (),
    get: |s| s.limit_frame_rate,
    put: |s, on| s.limit_frame_rate = on,
    live: Live::Own(AtomicBool::new(false)),
    after: refresh,
    socket: true,
    app: OnceLock::new(),
};

pub static MAX_FPS: Count<Settings> = Count {
    name: "max_fps",
    label: "settings-visuals-max-fps",
    search: &[
        "fps",
        "frame rate",
        "frames",
        "performance",
        "battery",
        "cap",
    ],
    shape: Bounds {
        min: visuals::FPS_MIN as f32,
        max: visuals::FPS_MAX as f32,
    },
    get: |s| s.max_fps,
    put: |s, fps| s.max_fps = fps,
    live: Live::Own(AtomicU32::new(visuals::MAX_FPS)),
    after: refresh,
    socket: true,
    app: OnceLock::new(),
};

pub static LOWER_IN_BACKGROUND: Toggle<Settings> = Toggle {
    name: "lower_in_background",
    label: "settings-visuals-background",
    search: &[
        "fps",
        "frame rate",
        "focus",
        "unfocused",
        "battery",
        "background",
    ],
    shape: (),
    get: |s| s.lower_in_background,
    put: |s, on| s.lower_in_background = on,
    live: Live::Own(AtomicBool::new(false)),
    after: refresh,
    socket: true,
    app: OnceLock::new(),
};

pub static BACKGROUND_FPS: Count<Settings> = Count {
    name: "background_fps",
    label: "settings-visuals-background",
    search: &[
        "fps",
        "frame rate",
        "focus",
        "unfocused",
        "battery",
        "background",
    ],
    shape: Bounds {
        min: visuals::FPS_MIN as f32,
        max: visuals::FPS_MAX as f32,
    },
    get: |s| s.background_fps,
    put: |s, fps| s.background_fps = fps,
    live: Live::Own(AtomicU32::new(visuals::BACKGROUND_FPS)),
    after: refresh,
    socket: true,
    app: OnceLock::new(),
};

pub static HIGH_DPI: Toggle<Settings> = Toggle {
    name: "high_dpi",
    label: "settings-visuals-high-dpi",
    search: &[
        "retina",
        "hidpi",
        "resolution",
        "render scale",
        "sharp",
        "performance",
    ],
    shape: (),
    get: |s| s.high_dpi,
    put: |s, on| s.high_dpi = on,
    live: Live::Own(AtomicBool::new(false)),
    after: refresh,
    socket: true,
    app: OnceLock::new(),
};

/// One of the library's totals in the menubar. They share a settings row.
macro_rules! library_total {
    ($name:ident, $field:ident, $stock:literal) => {
        pub static $name: Toggle<Settings> = Toggle {
            name: concat!("library_totals.", stringify!($field)),
            label: "settings-appearance-library-totals",
            search: &[
                "menu bar", "number", "count", "tracks", "albums", "artists", "genres", "time",
                "plays",
            ],
            shape: (),
            get: |s| s.library_totals.$field,
            put: |s, on| s.library_totals.$field = on,
            live: Live::Own(AtomicBool::new($stock)),
            after: refresh,
            socket: false,
            app: OnceLock::new(),
        };
    };
}

library_total!(LIBRARY_TRACKS, tracks, true);
library_total!(LIBRARY_ALBUMS, albums, false);
library_total!(LIBRARY_ARTISTS, artists, false);
library_total!(LIBRARY_GENRES, genres, false);
library_total!(LIBRARY_TIME, time, false);
library_total!(LIBRARY_PLAYS, plays, false);

pub static SHOW_IN: Choice<Settings, ShowIn> = Choice {
    name: "show_in",
    label: "settings-application-show-in",
    search: &[
        "show album",
        "show artist",
        "filter album",
        "filter artist",
        "metadata",
        "query",
        "filter",
        "search",
        "click",
    ],
    shape: (),
    get: |s| s.show_in,
    put: |s, pick| s.show_in = pick,
    live: Live::Own(AtomicU8::new(0)),
    after: refresh,
    socket: true,
    app: OnceLock::new(),
};

pub static SEARCH_WHOLE: Choice<Settings, SearchWhole> = Choice {
    name: "search_whole",
    label: "quick-play-whole",
    search: &["quick play", "search", "click", "enter", "open", "view"],
    shape: (),
    get: |s| s.search_whole,
    put: |s, pick| s.search_whole = pick,
    live: Live::Own(AtomicU8::new(1)),
    after: refresh,
    socket: false,
    app: OnceLock::new(),
};

pub static SEARCH_TRACK: Choice<Settings, SearchTrack> = Choice {
    name: "search_track",
    label: "quick-play-track",
    search: &["quick play", "search", "click", "enter", "queue"],
    shape: (),
    get: |s| s.search_track,
    put: |s, pick| s.search_track = pick,
    live: Live::Own(AtomicU8::new(0)),
    after: refresh,
    socket: false,
    app: OnceLock::new(),
};

pub static SEARCH_KEEP_OPEN: Toggle<Settings> = Toggle {
    name: "search_keep_open",
    label: "quick-play-keep-open",
    search: &["quick play", "search", "close", "dismiss"],
    shape: (),
    get: |s| s.search_keep_open,
    put: |s, on| s.search_keep_open = on,
    live: Live::Own(AtomicBool::new(false)),
    after: refresh,
    socket: false,
    app: OnceLock::new(),
};

pub static SEARCH_DIM: Toggle<Settings> = Toggle {
    name: "search_dim",
    label: "quick-play-dim",
    search: &["quick play", "search", "dark", "background", "backdrop"],
    shape: (),
    get: |s| s.search_dim,
    put: |s, on| s.search_dim = on,
    live: Live::Own(AtomicBool::new(true)),
    after: refresh,
    socket: false,
    app: OnceLock::new(),
};

pub static QUEUE_GROUPINGS: Choice<Settings, GroupingAdd> = Choice {
    name: "queue_groupings",
    label: "settings-playback-grouping-adds",
    search: &["grouping", "medley", "queue", "playlist", "add", "ask"],
    shape: (),
    get: |s| s.queue_groupings,
    put: |s, pick| s.queue_groupings = pick,
    live: Live::Own(AtomicU8::new(0)),
    after: refresh,
    socket: false,
    app: OnceLock::new(),
};

pub static PLAYLIST_GROUPINGS: Choice<Settings, GroupingAdd> = Choice {
    name: "playlist_groupings",
    label: "settings-playback-grouping-adds",
    search: &["grouping", "medley", "queue", "playlist", "add", "ask"],
    shape: (),
    get: |s| s.playlist_groupings,
    put: |s, pick| s.playlist_groupings = pick,
    live: Live::Own(AtomicU8::new(0)),
    after: refresh,
    socket: false,
    app: OnceLock::new(),
};

/// In seed order.
pub static CORE: &[&dyn Seed<Settings>] = &[
    &APP_FONT_SIZE,
    &UI_SCALE,
    &WORKSPACE_ICONS,
    &FOLD_CASE,
    &NAMELESS_LAST,
    &SHOW_READINGS,
    &LEADING_ZERO,
    &SPLIT_GENRE_COMPOUNDS,
    &BREAK_HARD_LINKS,
    &QUIT_TO_TRAY,
    &REFRESH_SHIPPED_WORKSPACES,
    &CTL_ENABLED,
    &TRACK_NOTIFICATIONS,
    &RESUME_LONG_TRACKS,
    &RESUME_MIN_MINUTES,
    &VOLUME_BOOST,
    &DESIGN_MODE,
    &RESIZE_LOCK,
    &PANEL_DRAGGED,
    &LIMIT_FRAME_RATE,
    &MAX_FPS,
    &LOWER_IN_BACKGROUND,
    &BACKGROUND_FPS,
    &HIGH_DPI,
    &LIBRARY_TRACKS,
    &LIBRARY_ALBUMS,
    &LIBRARY_ARTISTS,
    &LIBRARY_GENRES,
    &LIBRARY_TIME,
    &LIBRARY_PLAYS,
    &SHOW_IN,
    &SEARCH_WHOLE,
    &SEARCH_TRACK,
    &SEARCH_KEEP_OPEN,
    &SEARCH_DIM,
    &QUEUE_GROUPINGS,
    &PLAYLIST_GROUPINGS,
];

pub fn seed_look(appearance: &AppearanceBundle, cx: &mut App) {
    for declared in LOOK {
        declared.seed(appearance, cx);
    }
}

/// After the look's file changed on disk. A value the edit left alone may be running ahead of its
/// save, so it stays.
pub fn reseed_look(before: &AppearanceBundle, after: &AppearanceBundle, cx: &mut App) {
    for declared in LOOK.iter().filter(|look| look.edited(before, after)) {
        declared.seed(after, cx);
    }
}

pub fn seed_early(settings: &Settings, cx: &mut App) {
    for declared in EARLY {
        declared.seed(settings, cx);
    }
}

pub fn seed_core(settings: &Settings, cx: &mut App) {
    for declared in CORE {
        declared.seed(settings, cx);
    }
    super::seeded();
}

/// After the settings file changed on disk. Only a value the edit itself changed is applied: one
/// that merely differs from the running copy may be a slider ahead of its save. Gives the names
/// it applied.
pub fn reseed_core(before: &Settings, after: &Settings, cx: &mut App) -> Vec<&'static str> {
    let mut applied = Vec::new();

    for declared in EARLY.iter().chain(CORE) {
        if declared.edited(before, after) && declared.differs(after) {
            declared.reseed(after, cx);
            applied.push(declared.name());
        }
    }

    applied
}
