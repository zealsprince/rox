use std::time::Duration;

use gpui::SharedString;
use rox_core::continuation;
use rox_core::settings::{self, GainModeSetting, ShuffleMode};
use rox_design::assets::icons;
use rox_design::palette;
use rox_playback::{broadcast, icy, pace};
use rox_services::catalog::Library;
use rox_services::discord_presence::DiscordPresence;
use rox_services::lastfm::Scrobbler;
use rox_services::player::{self, AbState, LoopMode, Player};

use crate::marks::Marks;

#[derive(Clone)]
pub struct Live<'a> {
    pub player: &'a Player,
    pub library: &'a Library,
    pub scrobbler: &'a Scrobbler,
    pub discord: &'a DiscordPresence,
    pub marks: Option<Marks>,
    pub shell: Shell,
    /// The argument the button carries beside its command, such as a layout's name.
    pub arg: Option<&'a str>,
}

#[derive(Clone, Default)]
pub struct Shell {
    pub mini: bool,
    /// The layout the window shows, when it's one of the look's saved layouts.
    pub layout: Option<SharedString>,
    /// The view each Navigation in the window shows. Read only for a button following
    /// [`VIEW_STATE`], since finding them walks the window's panels.
    pub views: Vec<SharedString>,
    /// The saved equalizer presets the bands match, with the equalizer on. Read only for a
    /// button [`needs_saved`] names, as is `workspace`.
    pub eq_presets: Vec<SharedString>,
    /// The workspace last applied or saved, by name.
    pub workspace: Option<SharedString>,
}

/// The state a button follows for its own layout.
pub const LAYOUT_STATE: &str = "app.layout";

/// The state a button follows for its own view.
pub const VIEW_STATE: &str = "app.view";

/// The state a button follows for its own speed.
pub const SPEED_STATE: &str = "player.speed_at";

const EQ_PRESET_STATE: &str = "player.eq_preset_at";
const WORKSPACE_STATE: &str = "app.workspace_at";
const RATING_STATE: &str = "player.rating_at";

/// A state that lights a button for its own command: the speed it sets, or the preset it picks.
macro_rules! own_state {
    ($id:expr, $label:literal, $action:literal, $icon:expr, $read:expr) => {
        StateSpec {
            id: $id,
            label_key: $label,
            action: $action,
            read: $read,
            cases: &[
                StateCase {
                    id: "inactive",
                    label_key: "button-state-eq-off",
                    icon: $icon,
                    color: "text",
                },
                StateCase {
                    id: "active",
                    label_key: "button-state-eq-on",
                    icon: $icon,
                    color: "accent",
                },
            ],
        }
    };
}

pub struct StateSpec {
    /// Stable forever: a saved layout holds it.
    pub id: &'static str,
    pub label_key: &'static str,
    pub cases: &'static [StateCase],
    pub action: &'static str,
    pub read: fn(&Live) -> &'static str,
}

pub struct StateCase {
    pub id: &'static str,
    pub label_key: &'static str,
    pub icon: &'static str,
    pub color: &'static str,
}

pub const STATES: &[StateSpec] = &[
    StateSpec {
        id: "player.playback",
        label_key: "button-state-playback",
        action: "toggle_playback",
        read: read_playback,
        cases: &[
            StateCase {
                id: "playing",
                label_key: "button-state-playback-playing",
                icon: icons::PAUSE,
                color: "text",
            },
            StateCase {
                id: "paused",
                label_key: "button-state-playback-paused",
                icon: icons::PLAY,
                color: "text",
            },
        ],
    },
    StateSpec {
        id: "player.favourite",
        label_key: "button-state-favourite",
        action: "toggle_favourite",
        read: read_favourite,
        cases: &[
            StateCase {
                id: "on",
                label_key: "button-state-favourite-on",
                icon: icons::HEART_FILLED,
                color: "accent",
            },
            StateCase {
                id: "half",
                label_key: "button-state-favourite-half",
                icon: icons::HEART_HALF,
                color: "accent",
            },
            StateCase {
                id: "off",
                label_key: "button-state-favourite-off",
                icon: icons::HEART,
                color: "text",
            },
            StateCase {
                id: "none",
                label_key: "button-state-favourite-none",
                icon: icons::HEART,
                color: "text_faint",
            },
        ],
    },
    StateSpec {
        id: "player.repeat",
        label_key: "button-state-repeat",
        action: "cycle_loop",
        read: read_repeat,
        cases: &[
            StateCase {
                id: "off",
                label_key: "button-state-repeat-off",
                icon: icons::REPEAT,
                color: "text_faint",
            },
            StateCase {
                id: "all",
                label_key: "button-state-repeat-all",
                icon: icons::REPEAT,
                color: "accent",
            },
            StateCase {
                id: "one",
                label_key: "button-state-repeat-one",
                icon: icons::REPEAT_1,
                color: "accent",
            },
        ],
    },
    StateSpec {
        id: "player.shuffle",
        label_key: "button-state-shuffle",
        action: "cycle_shuffle_mode",
        read: read_shuffle,
        cases: &[
            StateCase {
                id: "random",
                label_key: "button-state-shuffle-random",
                icon: icons::SHUFFLE,
                color: "text",
            },
            StateCase {
                id: "similar",
                label_key: "button-state-shuffle-similar",
                icon: icons::RADIO,
                color: "text",
            },
            StateCase {
                id: "albums",
                label_key: "button-state-shuffle-albums",
                icon: icons::DISC,
                color: "text",
            },
        ],
    },
    StateSpec {
        id: "player.keep_groupings",
        label_key: "button-state-keep-groupings",
        action: "toggle_keep_groupings",
        read: read_keep_groupings,
        cases: &[
            StateCase {
                id: "off",
                label_key: "button-state-keep-groupings-off",
                icon: icons::LINK,
                color: "text_faint",
            },
            StateCase {
                id: "on",
                label_key: "button-state-keep-groupings-on",
                icon: icons::LINK,
                color: "accent",
            },
        ],
    },
    StateSpec {
        id: "player.shuffle_on",
        label_key: "button-state-shuffling",
        action: "toggle_shuffle",
        read: read_shuffle_on,
        cases: &[
            StateCase {
                id: "on",
                label_key: "button-state-shuffling-on",
                icon: icons::SHUFFLE,
                color: "accent",
            },
            StateCase {
                id: "off",
                label_key: "button-state-shuffling-off",
                icon: icons::LIST_ORDERED,
                color: "text_faint",
            },
        ],
    },
    StateSpec {
        id: "player.mute",
        label_key: "button-state-mute",
        action: "toggle_mute",
        read: read_mute,
        cases: &[
            StateCase {
                id: "muted",
                label_key: "button-state-mute-muted",
                icon: icons::VOLUME_X,
                color: "text_faint",
            },
            StateCase {
                id: "unmuted",
                label_key: "button-state-mute-unmuted",
                icon: icons::VOLUME_2,
                color: "text",
            },
        ],
    },
    StateSpec {
        id: "player.stop_after",
        label_key: "button-state-stop-after",
        action: "toggle_stop_after",
        read: read_stop_after,
        cases: &[
            StateCase {
                id: "armed",
                label_key: "button-state-stop-after-armed",
                icon: icons::STOP,
                color: "accent",
            },
            StateCase {
                id: "off",
                label_key: "button-state-stop-after-off",
                icon: icons::SQUARE_DASHED,
                color: "text_faint",
            },
        ],
    },
    StateSpec {
        id: "player.ab_repeat",
        label_key: "button-state-ab-repeat",
        action: "ab_repeat",
        read: read_ab_repeat,
        cases: &[
            StateCase {
                id: "off",
                label_key: "button-state-ab-repeat-off",
                icon: icons::MOVE_HORIZONTAL,
                color: "text_faint",
            },
            StateCase {
                id: "a-set",
                label_key: "button-state-ab-repeat-a-set",
                icon: icons::FLAG,
                color: "text",
            },
            StateCase {
                id: "looping",
                label_key: "button-state-ab-repeat-looping",
                icon: icons::ITERATION_CCW,
                color: "accent",
            },
        ],
    },
    StateSpec {
        id: "player.continuation",
        label_key: "button-state-continuation",
        action: "toggle_continuation",
        read: read_continuation,
        cases: &[
            StateCase {
                id: "off",
                label_key: "button-state-continuation-off",
                icon: icons::INFINITY,
                color: "text_faint",
            },
            StateCase {
                id: "continue",
                label_key: "button-state-continuation-continue",
                icon: icons::INFINITY,
                color: "accent",
            },
            StateCase {
                id: "weighted",
                label_key: "button-state-continuation-weighted",
                icon: icons::INFINITY,
                color: "accent",
            },
        ],
    },
    StateSpec {
        id: "player.stop",
        label_key: "button-state-stop",
        action: "stop_playback",
        read: read_stop,
        cases: &[
            StateCase {
                id: "active",
                label_key: "button-state-stop-active",
                icon: icons::STOP,
                color: "text",
            },
            StateCase {
                id: "idle",
                label_key: "button-state-stop-idle",
                icon: icons::STOP,
                color: "text_faint",
            },
        ],
    },
    StateSpec {
        id: "player.crossfade",
        label_key: "button-state-crossfade",
        action: "toggle_crossfade",
        read: read_crossfade,
        cases: &[
            StateCase {
                id: "off",
                label_key: "button-state-crossfade-off",
                icon: icons::BLEND,
                color: "text_faint",
            },
            StateCase {
                id: "on",
                label_key: "button-state-crossfade-on",
                icon: icons::BLEND,
                color: "accent",
            },
        ],
    },
    StateSpec {
        id: "player.speed",
        label_key: "button-state-speed",
        action: "toggle_speed",
        read: read_speed,
        cases: &[
            StateCase {
                id: "normal",
                label_key: "button-state-speed-normal",
                icon: icons::GAUGE,
                color: "text_faint",
            },
            StateCase {
                id: "changed",
                label_key: "button-state-speed-changed",
                icon: icons::GAUGE,
                color: "accent",
            },
        ],
    },
    StateSpec {
        id: SPEED_STATE,
        label_key: "button-state-speed-at",
        action: "set_speed",
        read: read_speed_at,
        cases: &[
            StateCase {
                id: "inactive",
                label_key: "button-state-speed-at-inactive",
                icon: icons::GAUGE,
                color: "text_faint",
            },
            StateCase {
                id: "active",
                label_key: "button-state-speed-at-active",
                icon: icons::GAUGE,
                color: "accent",
            },
        ],
    },
    own_state!(
        "player.nightcore",
        "keymap-nightcore",
        "nightcore",
        icons::MOON,
        |live| pace_case(live, NIGHTCORE, true)
    ),
    own_state!(
        "player.daycore",
        "keymap-daycore",
        "daycore",
        icons::SUN,
        |live| pace_case(live, DAYCORE, true)
    ),
    own_state!(
        "player.normal_speed",
        "keymap-normal-speed",
        "normal_speed",
        icons::GAUGE,
        |live| pace_case(live, 1.0, false)
    ),
    StateSpec {
        id: "player.pitch",
        label_key: "button-state-pitch",
        action: "reset_pitch",
        read: read_pitch,
        cases: &[
            StateCase {
                id: "normal",
                label_key: "button-state-pitch-normal",
                icon: icons::MUSIC,
                color: "text_faint",
            },
            StateCase {
                id: "changed",
                label_key: "button-state-pitch-changed",
                icon: icons::MUSIC,
                color: "accent",
            },
        ],
    },
    own_state!(
        "player.pitch_at",
        "keymap-set-pitch",
        "set_pitch",
        icons::MUSIC,
        |live| pitch_case(live.arg, live.player.pitch())
    ),
    own_state!(
        "player.volume_at",
        "keymap-set-volume",
        "set_volume",
        icons::VOLUME_2,
        read_volume_at
    ),
    own_state!(
        EQ_PRESET_STATE,
        "keymap-eq-preset",
        "eq_preset",
        icons::SLIDERS,
        |live| own_case(
            live.shell
                .eq_presets
                .iter()
                .any(|name| live.arg == Some(name))
        )
    ),
    own_state!(
        "player.output_device_at",
        "keymap-output-device",
        "output_device",
        icons::HEADPHONES,
        |live| own_case(live.arg == Some(live.player.output_device().unwrap_or(DEFAULT_DEVICE)))
    ),
    own_state!(
        "player.sleep_at",
        "keymap-sleep-timer",
        "sleep_timer",
        icons::BED,
        read_sleep_at
    ),
    own_state!(
        "player.shuffle_by",
        "keymap-shuffle-by",
        "shuffle_by",
        icons::SHUFFLE,
        |live| own_case(
            live.player.shuffle() && live.arg == Some(shuffle_name(live.player.shuffle_mode()))
        )
    ),
    own_state!(
        RATING_STATE,
        "keymap-rate-playing",
        "rate_playing",
        icons::STAR,
        read_rating_at
    ),
    StateSpec {
        id: "player.crossfade_albums",
        label_key: "button-state-crossfade-albums",
        action: "toggle_crossfade_albums",
        read: read_crossfade_albums,
        cases: &[
            StateCase {
                id: "off",
                label_key: "button-state-crossfade-albums-off",
                icon: icons::BLEND,
                color: "text_faint",
            },
            StateCase {
                id: "on",
                label_key: "button-state-crossfade-albums-on",
                icon: icons::BLEND,
                color: "accent",
            },
        ],
    },
    StateSpec {
        id: "player.keep_pitch",
        label_key: "button-state-keep-pitch",
        action: "toggle_keep_pitch",
        read: read_keep_pitch,
        cases: &[
            StateCase {
                id: "off",
                label_key: "button-state-keep-pitch-off",
                icon: icons::GAUGE,
                color: "text_faint",
            },
            StateCase {
                id: "on",
                label_key: "button-state-keep-pitch-on",
                icon: icons::GAUGE,
                color: "accent",
            },
        ],
    },
    StateSpec {
        id: "player.sleep",
        label_key: "button-state-sleep",
        action: "sleep_off",
        read: read_sleep,
        cases: &[
            StateCase {
                id: "armed",
                label_key: "button-state-sleep-armed",
                icon: icons::BED,
                color: "accent",
            },
            StateCase {
                id: "off",
                label_key: "button-state-sleep-off",
                icon: icons::BED,
                color: "text_faint",
            },
        ],
    },
    StateSpec {
        id: "player.eq",
        label_key: "button-state-eq",
        action: "toggle_eq",
        read: read_eq,
        cases: &[
            StateCase {
                id: "on",
                label_key: "button-state-eq-on",
                icon: icons::SLIDERS,
                color: "accent",
            },
            StateCase {
                id: "off",
                label_key: "button-state-eq-off",
                icon: icons::SLIDERS,
                color: "text_faint",
            },
        ],
    },
    StateSpec {
        id: "player.exclusive_output",
        label_key: "button-state-exclusive-output",
        action: "toggle_exclusive_output",
        read: read_exclusive_output,
        cases: &[
            StateCase {
                id: "on",
                label_key: "button-state-exclusive-output-on",
                icon: icons::HEADPHONES,
                color: "accent",
            },
            StateCase {
                id: "off",
                label_key: "button-state-exclusive-output-off",
                icon: icons::HEADPHONES,
                color: "text_faint",
            },
        ],
    },
    StateSpec {
        id: "player.replaygain",
        label_key: "button-state-replaygain",
        action: "cycle_replaygain_mode",
        read: read_replaygain,
        cases: &[
            StateCase {
                id: "off",
                label_key: "button-state-replaygain-off",
                icon: icons::GAUGE,
                color: "text_faint",
            },
            StateCase {
                id: "track",
                label_key: "button-state-replaygain-track",
                icon: icons::GAUGE,
                color: "accent",
            },
            StateCase {
                id: "album",
                label_key: "button-state-replaygain-album",
                icon: icons::GAUGE,
                color: "accent",
            },
        ],
    },
    StateSpec {
        id: "app.theme",
        label_key: "button-state-theme",
        action: "toggle_theme",
        read: read_theme,
        cases: &[
            StateCase {
                id: "dark",
                label_key: "button-state-theme-dark",
                icon: icons::MOON,
                color: "text",
            },
            StateCase {
                id: "light",
                label_key: "button-state-theme-light",
                icon: icons::SUN,
                color: "text",
            },
        ],
    },
    own_state!(
        "app.theme_at",
        "keymap-set-theme",
        "set_theme",
        icons::CONTRAST,
        |live| own_case(live.arg == Some(theme_name(settings::theme())))
    ),
    own_state!(
        WORKSPACE_STATE,
        "keymap-open-workspace",
        "open_workspace",
        icons::LAYERS,
        |live| own_case(
            live.arg.is_some()
                && live.arg == live.shell.workspace.as_ref().map(SharedString::as_ref)
        )
    ),
    StateSpec {
        id: "app.design_mode",
        label_key: "button-state-design-mode",
        action: "toggle_design_mode",
        read: read_design_mode,
        cases: &[
            StateCase {
                id: "on",
                label_key: "button-state-design-mode-on",
                icon: icons::LAYOUT_DASHBOARD,
                color: "accent",
            },
            StateCase {
                id: "off",
                label_key: "button-state-design-mode-off",
                icon: icons::LAYOUT_DASHBOARD,
                color: "text_faint",
            },
        ],
    },
    StateSpec {
        id: "app.resize_lock",
        label_key: "button-state-resize-lock",
        action: "toggle_resize_lock",
        read: read_resize_lock,
        cases: &[
            StateCase {
                id: "locked",
                label_key: "button-state-resize-lock-locked",
                icon: icons::LOCK,
                color: "accent",
            },
            StateCase {
                id: "unlocked",
                label_key: "button-state-resize-lock-unlocked",
                icon: icons::LOCK_OPEN,
                color: "text_faint",
            },
        ],
    },
    StateSpec {
        id: "app.mini",
        label_key: "button-state-mini",
        action: "toggle_mini",
        read: read_mini,
        cases: &[
            StateCase {
                id: "mini",
                label_key: "button-state-mini-mini",
                icon: icons::MAXIMIZE,
                color: "text",
            },
            StateCase {
                id: "primary",
                label_key: "button-state-mini-primary",
                icon: icons::MINIMIZE,
                color: "text",
            },
        ],
    },
    StateSpec {
        id: LAYOUT_STATE,
        label_key: "button-state-layout",
        action: "switch_layout",
        read: read_layout,
        cases: &[
            StateCase {
                id: "inactive",
                label_key: "button-state-layout-inactive",
                icon: icons::MONITOR_PLAY,
                color: "text",
            },
            StateCase {
                id: "active",
                label_key: "button-state-layout-active",
                icon: icons::MONITOR_PLAY,
                color: "accent",
            },
            StateCase {
                id: "missing",
                label_key: "button-state-layout-missing",
                icon: icons::ALERT,
                color: "text_faint",
            },
        ],
    },
    StateSpec {
        id: VIEW_STATE,
        label_key: "button-state-view",
        action: "show_view",
        read: read_view,
        cases: &[
            StateCase {
                id: "inactive",
                label_key: "button-state-view-inactive",
                icon: icons::PANEL_LEFT,
                color: "text",
            },
            StateCase {
                id: "active",
                label_key: "button-state-view-active",
                icon: icons::PANEL_LEFT,
                color: "accent",
            },
        ],
    },
    StateSpec {
        id: "app.menubar",
        label_key: "button-state-menubar",
        action: "toggle_menubar",
        read: read_menubar,
        cases: &[
            StateCase {
                id: "shown",
                label_key: "button-state-menubar-shown",
                icon: icons::EYE,
                color: "accent",
            },
            StateCase {
                id: "hidden",
                label_key: "button-state-menubar-hidden",
                icon: icons::EYE_OFF,
                color: "text_faint",
            },
        ],
    },
    StateSpec {
        id: "app.decorations",
        label_key: "button-state-decorations",
        action: "toggle_decorations",
        read: read_decorations,
        cases: &[
            StateCase {
                id: "on",
                label_key: "button-state-decorations-on",
                icon: icons::APP_WINDOW,
                color: "accent",
            },
            StateCase {
                id: "off",
                label_key: "button-state-decorations-off",
                icon: icons::APP_WINDOW,
                color: "text_faint",
            },
        ],
    },
    StateSpec {
        id: "app.art_theming",
        label_key: "button-state-art-theming",
        action: "toggle_art_theming",
        read: read_art_theming,
        cases: &[
            StateCase {
                id: "on",
                label_key: "button-state-art-theming-on",
                icon: icons::DISC,
                color: "accent",
            },
            StateCase {
                id: "off",
                label_key: "button-state-art-theming-off",
                icon: icons::DISC,
                color: "text_faint",
            },
        ],
    },
    StateSpec {
        id: "app.quit_to_tray",
        label_key: "button-state-quit-to-tray",
        action: "toggle_quit_to_tray",
        read: read_quit_to_tray,
        cases: &[
            StateCase {
                id: "on",
                label_key: "button-state-quit-to-tray-on",
                icon: icons::MINIMIZE,
                color: "accent",
            },
            StateCase {
                id: "off",
                label_key: "button-state-quit-to-tray-off",
                icon: icons::MINIMIZE,
                color: "text_faint",
            },
        ],
    },
    StateSpec {
        id: "app.double_size",
        label_key: "button-state-double-size",
        action: "toggle_double_size",
        read: read_double_size,
        cases: &[
            StateCase {
                id: "on",
                label_key: "button-state-double-size-on",
                icon: icons::MAXIMIZE,
                color: "accent",
            },
            StateCase {
                id: "off",
                label_key: "button-state-double-size-off",
                icon: icons::MAXIMIZE,
                color: "text_faint",
            },
        ],
    },
    StateSpec {
        id: "app.seams",
        label_key: "button-state-seams",
        action: "toggle_seams",
        read: read_seams,
        cases: &[
            StateCase {
                id: "on",
                label_key: "button-state-seams-on",
                icon: icons::COLUMNS_2,
                color: "accent",
            },
            StateCase {
                id: "off",
                label_key: "button-state-seams-off",
                icon: icons::COLUMNS_2,
                color: "text_faint",
            },
        ],
    },
    StateSpec {
        id: "app.readings",
        label_key: "button-state-readings",
        action: "toggle_readings",
        read: read_readings,
        cases: &[
            StateCase {
                id: "on",
                label_key: "button-state-readings-on",
                icon: icons::A_LARGE_SMALL,
                color: "accent",
            },
            StateCase {
                id: "off",
                label_key: "button-state-readings-off",
                icon: icons::A_LARGE_SMALL,
                color: "text_faint",
            },
        ],
    },
    StateSpec {
        id: "app.scrobbling",
        label_key: "button-state-scrobbling",
        action: "toggle_scrobbling",
        read: read_scrobbling,
        cases: &[
            StateCase {
                id: "on",
                label_key: "button-state-scrobbling-on",
                icon: icons::CLOUD_UPLOAD,
                color: "accent",
            },
            StateCase {
                id: "off",
                label_key: "button-state-scrobbling-off",
                icon: icons::CLOUD_OFF,
                color: "text_faint",
            },
        ],
    },
    StateSpec {
        id: "app.discord",
        label_key: "button-state-discord",
        action: "toggle_discord",
        read: read_discord,
        cases: &[
            StateCase {
                id: "on",
                label_key: "button-state-discord-on",
                icon: icons::GAMEPAD,
                color: "accent",
            },
            StateCase {
                id: "off",
                label_key: "button-state-discord-off",
                icon: icons::GAMEPAD,
                color: "text_faint",
            },
        ],
    },
    StateSpec {
        id: "app.broadcast",
        label_key: "button-state-broadcast",
        action: "toggle_broadcast",
        read: read_broadcast,
        cases: &[
            StateCase {
                id: "on",
                label_key: "button-state-broadcast-on",
                icon: icons::RADIO_TOWER,
                color: "accent",
            },
            StateCase {
                id: "off",
                label_key: "button-state-broadcast-off",
                icon: icons::RADIO_TOWER,
                color: "text_faint",
            },
        ],
    },
    StateSpec {
        id: "app.capture",
        label_key: "button-state-capture",
        action: "toggle_capture",
        read: read_capture,
        cases: &[
            StateCase {
                id: "on",
                label_key: "button-state-capture-on",
                icon: icons::CIRCLE_DOT,
                color: "accent",
            },
            StateCase {
                id: "off",
                label_key: "button-state-capture-off",
                icon: icons::CIRCLE_DOT,
                color: "text_faint",
            },
        ],
    },
    StateSpec {
        id: "app.watch_folders",
        label_key: "button-state-watch-folders",
        action: "toggle_watch_folders",
        read: read_watch_folders,
        cases: &[
            StateCase {
                id: "on",
                label_key: "button-state-watch-folders-on",
                icon: icons::FOLDER,
                color: "accent",
            },
            StateCase {
                id: "off",
                label_key: "button-state-watch-folders-off",
                icon: icons::FOLDER,
                color: "text_faint",
            },
        ],
    },
    StateSpec {
        id: "app.post_shader",
        label_key: "button-state-post-shader",
        action: "toggle_post_shader",
        read: read_post_shader,
        cases: &[
            StateCase {
                id: "on",
                label_key: "button-state-post-shader-on",
                icon: icons::BLEND,
                color: "accent",
            },
            StateCase {
                id: "off",
                label_key: "button-state-post-shader-off",
                icon: icons::BLEND,
                color: "text_faint",
            },
        ],
    },
    StateSpec {
        id: "app.backdrop_shader",
        label_key: "button-state-backdrop-shader",
        action: "toggle_backdrop_shader",
        read: read_backdrop_shader,
        cases: &[
            StateCase {
                id: "on",
                label_key: "button-state-backdrop-shader-on",
                icon: icons::LAYERS,
                color: "accent",
            },
            StateCase {
                id: "off",
                label_key: "button-state-backdrop-shader-off",
                icon: icons::LAYERS,
                color: "text_faint",
            },
        ],
    },
    StateSpec {
        id: "app.backdrop_all_windows",
        label_key: "button-state-backdrop-all-windows",
        action: "toggle_backdrop_all_windows",
        read: read_backdrop_all_windows,
        cases: &[
            StateCase {
                id: "on",
                label_key: "button-state-backdrop-all-windows-on",
                icon: icons::APP_WINDOW,
                color: "accent",
            },
            StateCase {
                id: "off",
                label_key: "button-state-backdrop-all-windows-off",
                icon: icons::APP_WINDOW,
                color: "text_faint",
            },
        ],
    },
    StateSpec {
        id: "app.milkdrop_backdrop",
        label_key: "button-state-milkdrop-backdrop",
        action: "toggle_milkdrop_backdrop",
        read: read_milkdrop_backdrop,
        cases: &[
            StateCase {
                id: "on",
                label_key: "button-state-milkdrop-backdrop-on",
                icon: icons::AUDIO_LINES,
                color: "accent",
            },
            StateCase {
                id: "off",
                label_key: "button-state-milkdrop-backdrop-off",
                icon: icons::AUDIO_LINES,
                color: "text_faint",
            },
        ],
    },
    StateSpec {
        id: "app.milkdrop_hard_cuts",
        label_key: "button-state-milkdrop-hard-cuts",
        action: "toggle_milkdrop_hard_cuts",
        read: read_milkdrop_hard_cuts,
        cases: &[
            StateCase {
                id: "on",
                label_key: "button-state-milkdrop-hard-cuts-on",
                icon: icons::ACTIVITY,
                color: "accent",
            },
            StateCase {
                id: "off",
                label_key: "button-state-milkdrop-hard-cuts-off",
                icon: icons::ACTIVITY,
                color: "text_faint",
            },
        ],
    },
    StateSpec {
        id: "app.milkdrop_lock",
        label_key: "button-state-milkdrop-lock",
        action: "toggle_milkdrop_lock",
        read: read_milkdrop_lock,
        cases: &[
            StateCase {
                id: "locked",
                label_key: "button-state-milkdrop-lock-locked",
                icon: icons::PIN,
                color: "accent",
            },
            StateCase {
                id: "unlocked",
                label_key: "button-state-milkdrop-lock-unlocked",
                icon: icons::PIN_OFF,
                color: "text_faint",
            },
        ],
    },
];

/// None for an unknown id, so a layout from a newer build draws its fallback, not a misfire.
pub fn read_state(id: &str, live: &Live) -> Option<&'static str> {
    let spec = spec(id)?;

    Some((spec.read)(live))
}

fn spec(id: &str) -> Option<&'static StateSpec> {
    STATES.iter().find(|spec| spec.id == id)
}

const MARKED: &[&str] = &["player.favourite", RATING_STATE];

pub fn needs_marks(id: &str) -> bool {
    MARKED.contains(&id)
}

/// Whether a state reads the views showing, which [`Shell::views`] only holds when asked.
pub fn needs_views(id: &str) -> bool {
    id == VIEW_STATE
}

/// Whether a state compares with what's saved on disk, which [`Shell`] only holds when asked.
pub fn needs_saved(id: &str) -> bool {
    [EQ_PRESET_STATE, WORKSPACE_STATE].contains(&id)
}

/// The state that lights a button for its own command and argument, if the command has one.
pub fn own_state(command: &str) -> Option<&'static StateSpec> {
    STATES
        .iter()
        .find(|spec| spec.action == command && is_own(spec))
}

/// Whether a state reads the button's own argument, so two buttons following it can differ.
pub fn is_own(spec: &StateSpec) -> bool {
    spec.cases.first().is_some_and(|case| case.id == "inactive")
}

fn read_playback(live: &Live) -> &'static str {
    if live.player.is_playing() {
        "playing"
    } else {
        "paused"
    }
}

fn read_favourite(live: &Live) -> &'static str {
    match live.marks {
        Some(marks @ Marks { id: Some(_), .. }) if marks.half() => "half",
        Some(Marks {
            id: Some(_),
            favourite: true,
            ..
        }) => "on",
        Some(Marks { id: Some(_), .. }) => "off",
        _ => "none",
    }
}

fn read_repeat(live: &Live) -> &'static str {
    match live.player.loop_mode() {
        LoopMode::Off => "off",
        LoopMode::All => "all",
        LoopMode::One => "one",
    }
}

fn read_shuffle(live: &Live) -> &'static str {
    match live.player.shuffle_mode() {
        ShuffleMode::Random => "random",
        ShuffleMode::Similar => "similar",
        ShuffleMode::Albums => "albums",
    }
}

fn read_shuffle_on(live: &Live) -> &'static str {
    if live.player.shuffle() { "on" } else { "off" }
}

fn read_mute(live: &Live) -> &'static str {
    if live.player.muted() {
        "muted"
    } else {
        "unmuted"
    }
}

fn read_stop_after(live: &Live) -> &'static str {
    if live.player.stop_after() {
        "armed"
    } else {
        "off"
    }
}

fn read_ab_repeat(live: &Live) -> &'static str {
    match live.player.ab_state() {
        AbState::Off => "off",
        AbState::ASet(_) => "a-set",
        AbState::Looping(..) => "looping",
    }
}

fn read_continuation(live: &Live) -> &'static str {
    match live.player.continuation_mode() {
        continuation::Mode::Off => "off",
        continuation::Mode::Continue => "continue",
        continuation::Mode::Weighted => "weighted",
    }
}

fn read_stop(live: &Live) -> &'static str {
    if live.player.is_active() {
        "active"
    } else {
        "idle"
    }
}

fn read_crossfade(live: &Live) -> &'static str {
    if live.player.crossfade_secs() > 0.0 {
        "on"
    } else {
        "off"
    }
}

fn read_speed(live: &Live) -> &'static str {
    if live.player.speed() == 1.0 {
        "normal"
    } else {
        "changed"
    }
}

fn read_speed_at(live: &Live) -> &'static str {
    // The player's speed is where a glide is heading, and the button lights on arrival.
    if live.player.gliding() {
        return "inactive";
    }

    speed_case(live.arg, live.player.speed())
}

fn speed_case(arg: Option<&str>, speed: f32) -> &'static str {
    match arg.and_then(speed_arg) {
        Some(own) if pace::is_speed(own, speed) => "active",
        _ => "inactive",
    }
}

pub const NIGHTCORE: f32 = 1.25;
pub const DAYCORE: f32 = 0.85;

/// The argument that stands for the system's default output.
pub const DEFAULT_DEVICE: &str = "system-default";

fn own_case(own: bool) -> &'static str {
    if own { "active" } else { "inactive" }
}

fn read_pitch(live: &Live) -> &'static str {
    match live.player.pitch() == 0.0 {
        true => "normal",
        false => "changed",
    }
}

fn pitch_case(arg: Option<&str>, semitones: f32) -> &'static str {
    let own = arg.and_then(pitch_arg);

    own_case(own.is_some_and(|own| pace::is_pitch(own, semitones)))
}

/// For the speeds that set the pitch shift back to 0. `drops_pitch` for one that goes with Keep
/// Pitch off.
fn pace_case(live: &Live, speed: f32, drops_pitch: bool) -> &'static str {
    let there = !live.player.gliding()
        && pace::is_speed(live.player.speed(), speed)
        && live.player.pitch() == 0.0;

    own_case(there && !(drops_pitch && live.player.keep_pitch()))
}

fn read_volume_at(live: &Live) -> &'static str {
    let own = live.arg.and_then(percent_arg);

    own_case(
        !live.player.muted() && own.is_some_and(|own| (own - live.player.volume()).abs() < 0.005),
    )
}

/// The volume a command's argument names in percent, as the player takes it.
pub fn percent_arg(arg: &str) -> Option<f32> {
    let percent: u8 = arg.parse().ok()?;

    (percent <= 100).then(|| f32::from(percent) / 100.0)
}

fn read_sleep_at(live: &Live) -> &'static str {
    let own = live.arg.and_then(minutes_arg);

    own_case(own.is_some() && own == live.player.sleep_set_for())
}

/// The time a command's argument names in minutes, up to a day.
pub fn minutes_arg(arg: &str) -> Option<Duration> {
    let minutes: u64 = arg.parse().ok()?;

    (1..=24 * 60)
        .contains(&minutes)
        .then(|| Duration::from_secs(minutes * 60))
}

fn read_rating_at(live: &Live) -> &'static str {
    let own = live.arg.and_then(stars_arg);
    let rating = live
        .marks
        .filter(|marks| marks.id.is_some())
        .map(|marks| marks.rating);

    own_case(own.is_some() && own == rating)
}

/// The rating a command's argument names in whole stars, 0 for none, as the library holds it.
pub fn stars_arg(arg: &str) -> Option<u8> {
    let stars: u8 = arg.parse().ok()?;

    (stars <= 5).then(|| stars * 20)
}

/// How a command's argument writes a shuffle order.
pub fn shuffle_name(mode: ShuffleMode) -> &'static str {
    match mode {
        ShuffleMode::Random => "random",
        ShuffleMode::Similar => "similar",
        ShuffleMode::Albums => "albums",
    }
}

/// How a command's argument writes a theme.
pub fn theme_name(theme: settings::Theme) -> &'static str {
    match theme {
        settings::Theme::Light => "light",
        settings::Theme::Dark => "dark",
        settings::Theme::System => "system",
    }
}

/// The speed a command's argument names, held to the range the player takes. Written with a
/// point in every language: `1.5`.
pub fn speed_arg(arg: &str) -> Option<f32> {
    let speed: f64 = arg.parse().ok()?;

    speed.is_finite().then(|| pace::clamp_speed(speed) as f32)
}

/// The shift a command's argument names, in semitones, held to the range the player takes.
/// Written with a point in every language: `-1.5`.
pub fn pitch_arg(arg: &str) -> Option<f32> {
    let semitones: f64 = arg.parse().ok()?;

    semitones
        .is_finite()
        .then(|| pace::clamp_pitch(semitones) as f32)
}

fn read_keep_groupings(live: &Live) -> &'static str {
    if live.player.keep_groupings() {
        "on"
    } else {
        "off"
    }
}

fn read_crossfade_albums(live: &Live) -> &'static str {
    if live.player.crossfade_albums() {
        "on"
    } else {
        "off"
    }
}

fn read_keep_pitch(live: &Live) -> &'static str {
    if live.player.keep_pitch() {
        "on"
    } else {
        "off"
    }
}

fn read_sleep(live: &Live) -> &'static str {
    if live.player.sleep_remaining().is_some() {
        "armed"
    } else {
        "off"
    }
}

fn read_replaygain(live: &Live) -> &'static str {
    match live.player.replay_gain().mode {
        GainModeSetting::Off => "off",
        GainModeSetting::Track => "track",
        GainModeSetting::Album => "album",
    }
}

fn read_exclusive_output(live: &Live) -> &'static str {
    if live.player.exclusive_output() {
        "on"
    } else {
        "off"
    }
}

fn read_eq(_live: &Live) -> &'static str {
    if player::eq_enabled() { "on" } else { "off" }
}

fn read_theme(_live: &Live) -> &'static str {
    match palette::mode() {
        palette::Mode::Dark => "dark",
        palette::Mode::Light => "light",
    }
}

fn read_design_mode(_live: &Live) -> &'static str {
    if settings::design_mode() { "on" } else { "off" }
}

fn read_resize_lock(_live: &Live) -> &'static str {
    if settings::resize_lock() {
        "locked"
    } else {
        "unlocked"
    }
}

fn read_mini(live: &Live) -> &'static str {
    if live.shell.mini { "mini" } else { "primary" }
}

fn read_layout(live: &Live) -> &'static str {
    let showing = live.shell.layout.as_ref().map(SharedString::as_ref);

    layout_case(live.arg, showing, |name| {
        settings::layouts::names().iter().any(|held| held == name)
    })
}

fn layout_case(
    arg: Option<&str>,
    showing: Option<&str>,
    known: impl Fn(&str) -> bool,
) -> &'static str {
    let Some(name) = arg else {
        return "missing";
    };

    if showing == Some(name) {
        "active"
    } else if known(name) {
        "inactive"
    } else {
        "missing"
    }
}

fn read_view(live: &Live) -> &'static str {
    view_case(live.arg, &live.shell.views)
}

/// A view's name only keys it within its own Navigation, so the button lights while any
/// Navigation in the window shows a view by that name.
fn view_case(arg: Option<&str>, showing: &[SharedString]) -> &'static str {
    match arg {
        Some(name) if showing.iter().any(|shown| shown.as_ref() == name) => "active",
        _ => "inactive",
    }
}

fn read_menubar(_live: &Live) -> &'static str {
    if settings::hide_menubar() {
        "hidden"
    } else {
        "shown"
    }
}

fn read_decorations(_live: &Live) -> &'static str {
    if settings::os_decorations() {
        "on"
    } else {
        "off"
    }
}

fn read_art_theming(_live: &Live) -> &'static str {
    if palette::art_theming() { "on" } else { "off" }
}

fn read_quit_to_tray(_live: &Live) -> &'static str {
    if settings::quit_to_tray() {
        "on"
    } else {
        "off"
    }
}

fn read_double_size(_live: &Live) -> &'static str {
    if settings::double_size() { "on" } else { "off" }
}

fn read_seams(_live: &Live) -> &'static str {
    if settings::seams() { "on" } else { "off" }
}

fn read_readings(_live: &Live) -> &'static str {
    if settings::show_readings() {
        "on"
    } else {
        "off"
    }
}

fn read_scrobbling(live: &Live) -> &'static str {
    if live.scrobbler.scrobbling() {
        "on"
    } else {
        "off"
    }
}

fn read_discord(live: &Live) -> &'static str {
    if live.discord.enabled() { "on" } else { "off" }
}

fn read_broadcast(_live: &Live) -> &'static str {
    if broadcast::enabled() { "on" } else { "off" }
}

fn read_capture(_live: &Live) -> &'static str {
    if icy::capturing() { "on" } else { "off" }
}

fn read_watch_folders(live: &Live) -> &'static str {
    if live.library.watch_on() { "on" } else { "off" }
}

fn read_post_shader(_live: &Live) -> &'static str {
    if settings::post_shader_on() {
        "on"
    } else {
        "off"
    }
}

fn read_backdrop_shader(_live: &Live) -> &'static str {
    if settings::backdrop_shader_on() {
        "on"
    } else {
        "off"
    }
}

fn read_backdrop_all_windows(_live: &Live) -> &'static str {
    if palette::backdrop_all_windows() {
        "on"
    } else {
        "off"
    }
}

fn read_milkdrop_hard_cuts(_live: &Live) -> &'static str {
    if settings::backdrop_visual().hard_cuts {
        "on"
    } else {
        "off"
    }
}

fn read_milkdrop_backdrop(_live: &Live) -> &'static str {
    if settings::backdrop_visual().enabled {
        "on"
    } else {
        "off"
    }
}

fn read_milkdrop_lock(_live: &Live) -> &'static str {
    if settings::backdrop_visual().locked {
        "locked"
    } else {
        "unlocked"
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    use rox_design::palette;

    #[test]
    fn a_layout_button_reads_its_own_layout() {
        let known = |name: &str| name == "Cinema" || name == "Default";

        assert_eq!(layout_case(Some("Cinema"), Some("Cinema"), known), "active");
        assert_eq!(
            layout_case(Some("Cinema"), Some("Default"), known),
            "inactive"
        );
        assert_eq!(layout_case(Some("Cinema"), None, known), "inactive");
        assert_eq!(layout_case(Some("Gone"), Some("Default"), known), "missing");
        assert_eq!(layout_case(None, Some("Cinema"), known), "missing");
    }

    #[test]
    fn a_view_button_lights_while_its_view_shows() {
        let showing = |names: &[&'static str]| -> Vec<SharedString> {
            names.iter().map(|name| SharedString::from(*name)).collect()
        };

        assert_eq!(view_case(Some("Lyrics"), &showing(&["Lyrics"])), "active");
        assert_eq!(view_case(Some("Lyrics"), &showing(&["Songs"])), "inactive");
        assert_eq!(
            view_case(Some("Lyrics"), &showing(&["Songs", "Lyrics"])),
            "active",
            "a second Navigation showing it counts"
        );
        assert_eq!(view_case(Some("Lyrics"), &[]), "inactive", "no Navigation");
        assert_eq!(view_case(None, &showing(&["Lyrics"])), "inactive");

        assert!(needs_views(VIEW_STATE));
        assert!(!needs_views(LAYOUT_STATE));
        assert_eq!(spec(VIEW_STATE).map(|spec| spec.action), Some("show_view"));
    }

    #[test]
    fn a_speed_button_lights_at_its_own_speed() {
        assert_eq!(speed_case(Some("1.5"), 1.5), "active");
        assert_eq!(speed_case(Some("1.5"), 1.25), "inactive");
        assert_eq!(speed_case(Some("1"), 1.0), "active");
        assert_eq!(
            speed_case(Some("0.85"), 0.850_000_1),
            "active",
            "a speed set by the slider counts"
        );
        assert_eq!(speed_case(Some("9"), 2.0), "active", "out of range is held");
        assert_eq!(speed_case(Some("fast"), 1.0), "inactive");
        assert_eq!(speed_case(Some("NaN"), 1.0), "inactive");
        assert_eq!(speed_case(None, 1.0), "inactive");

        assert_eq!(spec(SPEED_STATE).map(|spec| spec.action), Some("set_speed"));
    }

    #[test]
    fn a_pitch_button_lights_at_its_own_shift() {
        assert_eq!(pitch_case(Some("3"), 3.0), "active");
        assert_eq!(pitch_case(Some("+3"), 3.0), "active");
        assert_eq!(pitch_case(Some("-1.5"), -1.5), "active");
        assert_eq!(pitch_case(Some("3"), 3.1), "inactive");
        assert_eq!(pitch_case(Some("0"), 0.0), "active");
        assert_eq!(pitch_case(Some("40"), 12.0), "active", "held to the range");

        for odd in [Some("high"), Some("inf"), None] {
            assert_eq!(pitch_case(odd, 0.0), "inactive");
        }
    }

    #[test]
    fn an_argument_out_of_range_names_nothing() {
        assert_eq!(percent_arg("75"), Some(0.75));
        assert_eq!(percent_arg("0"), Some(0.0));
        assert_eq!(minutes_arg("90"), Some(Duration::from_secs(5400)));
        assert_eq!(stars_arg("4"), Some(80));
        assert_eq!(stars_arg("0"), Some(0));

        for odd in ["", "101", "-1", "loud", "7.5"] {
            assert_eq!(percent_arg(odd), None, "{odd}");
        }
        for odd in ["", "0", "1441", "-15"] {
            assert_eq!(minutes_arg(odd), None, "{odd}");
        }
        for odd in ["", "6", "255"] {
            assert_eq!(stars_arg(odd), None, "{odd}");
        }
    }

    #[test]
    fn a_command_that_picks_one_of_several_has_a_state_of_its_own() {
        for (command, state) in [
            ("switch_layout", LAYOUT_STATE),
            ("show_view", VIEW_STATE),
            ("set_speed", SPEED_STATE),
            ("nightcore", "player.nightcore"),
            ("set_volume", "player.volume_at"),
            ("set_pitch", "player.pitch_at"),
            ("rate_playing", RATING_STATE),
        ] {
            assert_eq!(own_state(command).map(|spec| spec.id), Some(state));
        }

        for command in [
            "toggle_mute",
            "stop_playback",
            "sleep_off",
            "toggle_theme",
            "",
        ] {
            assert!(own_state(command).is_none(), "{command}");
        }
    }

    /// Saved buttons hold these ids.
    #[test]
    fn the_speed_state_keeps_its_two_cases() {
        let speed = spec("player.speed").expect("the speed state is in the catalog");
        let ids: Vec<&str> = speed.cases.iter().map(|case| case.id).collect();

        assert_eq!(ids, ["normal", "changed"]);
        assert_eq!(speed.action, "toggle_speed");
    }

    #[test]
    fn every_state_case_is_reachable() {
        for spec in STATES {
            assert!(!spec.cases.is_empty(), "{} has no cases", spec.id);

            for (i, case) in spec.cases.iter().enumerate() {
                let dupe = spec.cases[..i].iter().any(|other| other.id == case.id);
                assert!(!dupe, "{} repeats case {}", spec.id, case.id);
            }
        }
    }

    #[test]
    fn stock_icons_are_in_the_catalog() {
        for spec in STATES {
            for case in spec.cases {
                assert!(
                    icons::CATALOG.contains(&case.icon),
                    "{}/{} seeds {}, which is not in the icon catalog",
                    spec.id,
                    case.id,
                    case.icon
                );
            }
        }
    }

    #[test]
    fn stock_colours_name_real_roles() {
        for spec in STATES {
            for case in spec.cases {
                assert!(
                    palette::ROLES.iter().any(|role| role.name == case.color),
                    "{}/{} seeds colour {}, which is not a palette role",
                    spec.id,
                    case.id,
                    case.color
                );
            }
        }
    }

    #[test]
    fn state_ids_are_unique() {
        for (i, spec) in STATES.iter().enumerate() {
            let dupe = STATES[..i].iter().any(|other| other.id == spec.id);
            assert!(!dupe, "{} is listed twice", spec.id);
        }
    }

    #[test]
    fn marked_states_exist() {
        for id in MARKED {
            assert!(spec(id).is_some(), "{id} is marked but not a state");
        }
    }

    #[test]
    fn read_state_refuses_an_unknown_id() {
        assert!(spec("player.nonsense").is_none());
        assert!(spec("").is_none());
        assert!(spec("player.repeat").is_some());
    }
}
