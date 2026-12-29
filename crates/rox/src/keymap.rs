//! gpui has no keymap remove, so every rebind rebuilds it here; nothing else calls `bind_keys`.

use std::collections::BTreeMap;
use std::sync::{LazyLock, PoisonError, RwLock};

use gpui::{Action, App, Global, KeyBinding, Keystroke, Modifiers, SharedString, Window};

use rox_core::settings::Settings;

use rox_dock::{NextTab, OpenPanelSettings, PrevTab, ToggleZoom};
use rox_panel_api::actions::{
    CloseWindow, CutPlaylistItem, FocusSearch, JumpToPlaying, PLAYLISTS_UNDO_CONTEXT,
    PastePlaylistItem, PickColor, PickOrder, SeekBackward, SeekForward, StampWord, TogglePlayback,
    TypeAheadNext, TypeAheadPrev,
};
use rox_panel_api::buttons::speed_arg;
use rox_panels::lyrics::StampLine;
use rox_panels::transport::{SPEEDS, speed_label};

use crate::commands::{
    self as extra, AddPlayingToPlaylist, CopyPlaying, Daycore, EditPlayingTags, EqPreset,
    Nightcore, NormalSpeed, OpenSettingsPage, OpenWorkspace, OutputDevice, PitchDown, PitchUp,
    PlayGenre, PlayPlaylist, RatePlaying, ResetPitch, RestartTrack, RevealPlaying, SetPitch,
    SetTheme, SetVolume, ShowPlayingAlbum, ShowPlayingArtist, ShuffleBy, SleepTimer, UndoQueue,
};
use crate::panels::canvas::{
    DeleteItem, GroupItem, NudgeDown, NudgeDownFar, NudgeLeft, NudgeLeftFar, NudgeRight,
    NudgeRightFar, NudgeUp, NudgeUpFar, Redo, SelectAllItems, StepOut, Undo, UngroupItem,
};
use crate::panels::navigation::steer::{
    JumpToPlayingIn, NextView, PrevView, ShowView, ToggleNavigationFold, ViewBack, ViewForward,
};
use crate::panels::navigation::tabs;

use crate::workspace::{
    AbClear, AbRepeat, AbortScan, AddBookmark, AddNamedBookmark, AddToQueue, AnalyzeTempo,
    BrowseWorkspaces, BuildAcoustic, ClearQueue, ClosePanelAction, ConvertLayoutToCanvas, Cue,
    CueClear, CueNext, CuePrev, CycleLoop, CycleReplayGainMode, CycleShuffleMode, DecreaseFontSize,
    DownloadLyrics, EditTags, ExportListens, FillSortNames, FindDuplicates, FlattenEq, HideApp,
    HideOthers, ImportWorkspace, IncreaseFontSize, MeasureReplayGain, NewEmptyWindow, NewWindow,
    NextBookmark, NextTrack, OpenAbout, OpenAddons, OpenChat, OpenCommandPalette, OpenComposition,
    OpenConsole, OpenDiscord, OpenEqualizer, OpenGoTo, OpenHealth, OpenPowerSearch,
    OpenPresetPicker, OpenQuickPlay, OpenRecap, OpenSettings, OpenSignals, OpenStats, OpenTasks,
    OpenWelcome, PlayNext, PlayRandom, PlaySimilar, PrevBookmark, PreviousTrack, Quit,
    RandomMilkdropPreset, RenameTrack, ReopenClosedPanel, ReportIssue, RescanLibrary,
    ResetFontSize, RomanizeLibrary, RunPluginAction, SaveLayout, SaveWorkspace, SetSpeed, SleepOff,
    SpeedDown, SpeedUp, StepBackward, StepForward, StopPlayback, SwitchLayout, TagGenres,
    ToggleArtTheming, ToggleArtTint, ToggleBackdropAllWindows, ToggleBackdropShader,
    ToggleBroadcast, ToggleCapture, ToggleContinuation, ToggleCrossfade, ToggleCrossfadeAlbums,
    ToggleDecorations, ToggleDesignMode, ToggleDiscord, ToggleDoubleSize, ToggleEq,
    ToggleExclusiveOutput, ToggleFavourite, ToggleKeepGroupings, ToggleKeepPitch, ToggleMenubar,
    ToggleMilkdropBackdrop, ToggleMilkdropHardCuts, ToggleMilkdropLock, ToggleMini, ToggleMute,
    TogglePostShader, ToggleQuitToTray, ToggleReadings, ToggleResizeLock, ToggleScrobbling,
    ToggleSeams, ToggleShuffle, ToggleSpeed, ToggleStopAfter, ToggleTheme, ToggleWatchFolders,
    TrashSelection, VolumeDown, VolumeUp,
};

const PLAYBACK: Option<&str> =
    Some("Workspace && !SearchInput && !TypeAhead && !MenuNav && !FocusedControl");

const SEEK: Option<&str> =
    Some("Workspace && !SearchInput && !TypeAhead && !MenuNav && !PanelNav && !FocusedControl");

const WORKSPACE: Option<&str> = Some("Workspace");

const LYRICS: Option<&str> = Some("LyricsEdit");

const TYPE_AHEAD: Option<&str> = Some(rox_panel_kit::TYPE_AHEAD_CYCLE_CONTEXT);

const UNDO: Option<&str> = Some("Canvas || QueueUndo || PlaylistsUndo");

const PLAYLISTS: Option<&str> = Some(PLAYLISTS_UNDO_CONTEXT);

/// Shallower than every context that keeps its own undo, so those win the same chord.
const REOPEN: Option<&str> = Some("Workspace || LayoutTree");

const CANVAS_ITEM: Option<&str> = Some("Canvas && CanvasSelected");

const CANVAS: Option<&str> = Some("Canvas");

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Group {
    Playback,
    Library,
    Windows,
    Browsing,
    View,
    Editing,
}

impl Group {
    pub const ALL: &'static [Group] = &[
        Group::Playback,
        Group::Library,
        Group::Windows,
        Group::Browsing,
        Group::View,
        Group::Editing,
    ];

    pub fn label(self) -> &'static str {
        match self {
            Group::Playback => rox_i18n::t_static("keymap-group-playback"),
            Group::Library => rox_i18n::t_static("keymap-group-library"),
            Group::Windows => rox_i18n::t_static("keymap-group-windows"),
            Group::Browsing => rox_i18n::t_static("keymap-group-browsing"),
            Group::View => rox_i18n::t_static("keymap-group-view"),
            Group::Editing => rox_i18n::t_static("keymap-group-editing"),
        }
    }

    pub fn icon(self) -> &'static str {
        use rox_design::assets::icons;
        match self {
            Group::Playback => icons::PLAY,
            Group::Library => icons::MUSIC,
            Group::Windows => icons::APP_WINDOW,
            Group::Browsing => icons::SEARCH,
            Group::View => icons::EYE,
            Group::Editing => icons::PENCIL,
        }
    }
}

#[derive(Clone, Copy, PartialEq)]
pub enum Reach {
    Global,
    Panel,
}

pub struct Command {
    /// Never rename it: that silently resets everyone's rebinds.
    pub id: &'static str,
    label_key: &'static str,
    description_key: &'static str,
    pub group: Group,
    pub context: Option<&'static str>,
    pub defaults: &'static [&'static str],
    pub reach: Reach,
    action_name: &'static str,
    build: fn(&str, Option<&str>) -> KeyBinding,
    /// What the command's argument names. None for a command that takes none.
    pub takes: Option<Takes>,
    carry: Option<Carry>,
    /// Whether it runs with no argument.
    bare: bool,
    /// Whether a button held on it runs it over and over.
    repeats: bool,
    /// Whether its default keys give way to one a keymap file has on another command.
    yields: bool,
}

/// The kind of thing a command's argument names, which decides how an editor picks it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Takes {
    Layout,
    /// A Navigation's view, by its name.
    View,
    /// A plugin's action, as `<plugin>/<action>`.
    PluginAction,
    /// A multiple of normal speed, as [`speed_arg`] reads it.
    Speed,
    /// A shift in semitones, as [`rox_panel_api::buttons::pitch_arg`] reads it.
    Pitch,
    /// In percent.
    Volume,
    /// A saved equalizer preset, by its name.
    EqPreset,
    /// An output device by the id its list gives it, or the system's default.
    OutputDevice,
    /// A playlist by its id in the library, which a rename leaves alone.
    Playlist,
    /// As `Playlist`, one that tracks can be added to.
    OwnPlaylist,
    Genre,
    Minutes,
    ShuffleOrder,
    /// In whole stars, 0 for none.
    Rating,
    SettingsPage,
    /// A workspace, by its name.
    Workspace,
    Theme,
}

/// Builds a command's action around its argument, for a press and for a key.
#[derive(Clone, Copy)]
struct Carry {
    action: fn(String) -> Box<dyn Action>,
    bind: fn(&str, Option<&str>, String) -> KeyBinding,
}

/// Splits a command and its argument, as buttons, canvas items and the keymap file hold them:
/// `switch_layout:Cinema`. The argument runs to the end, so it can hold the separator itself.
pub fn split(action: &str) -> (&str, Option<&str>) {
    match action.split_once(ARG) {
        Some((id, arg)) if !arg.is_empty() => (id, Some(arg)),
        Some((id, _)) => (id, None),
        None => (action, None),
    }
}

pub fn with_arg(id: &str, arg: &str) -> String {
    format!("{id}{ARG}{arg}")
}

const ARG: char = ':';

/// A label for a stored command: the argument's own wording for one that takes one.
pub fn action_label(action: &str) -> SharedString {
    let (id, arg) = split(action);
    let Some(command) = command(id) else {
        return SharedString::from(action.to_owned());
    };

    match (command.takes, arg) {
        (Some(Takes::Layout), Some(name)) => {
            rox_i18n::t!("keymap-switch-layout-to", name = name.to_string())
        }

        (Some(Takes::View), Some(name)) if id == JUMP_TO_PLAYING => {
            rox_i18n::t!(
                "keymap-jump-to-playing-in",
                name = tabs::label(name).to_string()
            )
        }

        (Some(Takes::View), Some(name)) => {
            rox_i18n::t!("keymap-show-view-to", name = tabs::label(name).to_string())
        }

        (Some(Takes::PluginAction), Some(name)) => crate::plugin_buttons::label(name)
            .unwrap_or_else(|| crate::plugin_buttons::missing(name)),

        (Some(Takes::Speed), Some(speed)) => {
            let speed = speed_arg(speed).map_or_else(|| speed.to_string(), speed_label);
            rox_i18n::t!("keymap-set-speed-to", speed = speed)
        }

        (Some(takes), Some(arg)) => rox_i18n::t!(
            "keymap-with-argument",
            command = command.label().to_string(),
            name = extra::named(takes, arg).to_string()
        ),

        _ => command.label(),
    }
}

impl Command {
    pub fn label(&self) -> SharedString {
        rox_i18n::t!(self.label_key)
    }

    pub fn description(&self) -> SharedString {
        rox_i18n::t!(self.description_key)
    }

    fn repeating(self) -> Self {
        Command {
            repeats: true,
            ..self
        }
    }

    fn yielding(self) -> Self {
        Command {
            yields: true,
            ..self
        }
    }

    /// The glyph the command palette draws. A command with a state has that state's own.
    pub fn icon(&self) -> &'static str {
        use rox_design::assets::icons;

        match self.id {
            // ── Playback ──
            "seek_backward" => icons::REWIND,
            "seek_forward" => icons::FAST_FORWARD,
            "step_backward" => icons::STEP_BACK,
            "step_forward" => icons::STEP_FORWARD,
            "previous_track" => icons::SKIP_BACK,
            "next_track" => icons::SKIP_FORWARD,
            "go_to_time" => icons::CLOCK,
            "ab_clear" | "cue_clear" | "flatten_eq" => icons::RESET,
            "bookmark" | "bookmark_named" | "prev_bookmark" | "next_bookmark" => icons::BOOKMARK,
            "cue" | "cue_prev" | "cue_next" => icons::FLAG,
            "play_random" => icons::DICE,
            "play_similar" => icons::WAND_SPARKLES,
            "clear_queue" => icons::LIST_X,
            "volume_up" => icons::VOLUME_2,
            "volume_down" => icons::VOLUME_1,
            "speed_up" | "speed_down" => icons::GAUGE,
            "pitch_up" | "pitch_down" => icons::MUSIC,
            "play_playlist" => icons::LIST_MUSIC,
            "play_genre" => icons::DISC,
            "restart_track" => icons::SEEK_BACK,
            "undo_queue" => icons::HISTORY,

            // ── Library ──
            "rename_track" => icons::PENCIL,
            "trash_selection" => icons::TRASH,
            "edit_tags" | "tag_genres" | "edit_playing_tags" => icons::TAG,
            "add_playing_to_playlist" => icons::LIST_MUSIC,
            "copy_playing" => icons::COPY,
            "reveal_playing" => icons::FOLDER,
            "play_next" | "add_to_queue" => icons::LIST_MUSIC,
            "rescan_library" => icons::REFRESH_CW,
            "abort_scan" => icons::BAN,
            "measure_replaygain" => icons::GAUGE,
            "analyze_tempo" | "open_health" => icons::ACTIVITY,
            "build_acoustic" => icons::AUDIO_WAVEFORM,
            "fill_sort_names" => icons::ALIGN_LEFT,
            "romanize_library" => icons::GLOBE,
            "download_lyrics" => icons::MIC,
            "find_duplicates" => icons::COPY,
            "open_power_search" | "open_quick_play" | "focus_search" => icons::SEARCH,
            "export_listens" => icons::UPLOAD,
            "open_command_palette" | "open_console" => icons::SQUARE_TERMINAL,
            "run_plugin_action" => icons::PLUG,

            // ── Browsing ──
            "reopen_closed_panel" => icons::HISTORY,
            "jump_to_playing" => icons::LOCATE,
            "pick_order" => icons::LIST_ORDERED,
            "show_playing_album" => icons::DISC,
            "show_playing_artist" => icons::USER,

            // ── Windows ──
            "new_window" => icons::PLUS,
            "new_empty_window" => icons::SQUARE_DASHED,
            "open_tasks" => icons::LIST_CHECKS,
            "open_addons" => icons::GALLERY,
            "open_equalizer" => icons::AUDIO_LINES,
            "open_preset_picker" | "random_milkdrop_preset" => icons::SPARKLES,
            "open_welcome" => icons::INFO,
            "open_about" => icons::LOGO,
            "report_issue" => icons::BUG,
            "open_chat" => icons::HASH,
            "open_discord" => icons::DISCORD,
            "open_settings" | "open_panel_settings" | "open_settings_page" => icons::SETTINGS,
            "open_stats" => icons::CHART_PIE,
            "open_recap" => icons::CALENDAR,
            "open_signals" => icons::AUDIO_WAVEFORM,
            "open_composition" => icons::LAYERS,
            "import_workspace" => icons::DOWNLOAD,
            "save_layout" | "save_workspace" => icons::SAVE,
            "close_window" => icons::CLOSE,
            "quit" => icons::POWER,
            "hide_app" | "hide_others" => icons::EYE_OFF,

            // ── View ──
            "toggle_zoom" => icons::MAXIMIZE,
            "increase_font_size" | "decrease_font_size" | "reset_font_size" => icons::A_LARGE_SMALL,
            "pick_color" | "toggle_art_tint" => icons::PALETTE,
            "convert_layout_to_canvas" | "switch_layout" => icons::LAYOUT_DASHBOARD,
            "view_back" | "prev_view" => icons::CHEVRON_LEFT,
            "view_forward" | "next_view" => icons::CHEVRON_RIGHT,
            "toggle_navigation_fold" => icons::PANEL_LEFT,

            _ => rox_panel_api::buttons::STATES
                .iter()
                .find(|spec| spec.action == self.id)
                .and_then(|spec| spec.cases.first())
                .map_or(self.group.icon(), |case| case.icon),
        }
    }

    pub fn runs_bare(&self) -> bool {
        self.bare
    }

    /// Lets a command that runs on its own carry an argument too.
    fn taking(self, takes: Takes, carry: Carry) -> Self {
        Command {
            takes: Some(takes),
            carry: Some(carry),
            ..self
        }
    }

    /// Whether it takes modifiers alone, held for as long as it's wanted.
    pub fn holds(&self) -> bool {
        self.id == PICK_COLOR
    }

    fn binding(&self, chord: &str) -> Option<KeyBinding> {
        if self.holds() && held_modifiers(chord).is_some() {
            return None;
        }

        let context = bound_context(chord, self.scope(chord));
        parses(chord).then(|| (self.build)(chord, context.as_deref()))
    }

    fn scope(&self, chord: &str) -> Option<&'static str> {
        if narrowed(self.context) && modified(chord) {
            WORKSPACE
        } else {
            self.context
        }
    }
}

/// The command a stored action runs, when it's global and carries the argument it needs, or
/// one it can do without.
fn runnable(action: &str) -> Option<(&'static Command, Option<&str>)> {
    let (id, arg) = split(action);
    let command = command(id).filter(|command| command.reach == Reach::Global)?;

    let runs = match arg {
        Some(_) => command.carry.is_some(),
        None => command.bare,
    };
    runs.then_some((command, arg))
}

pub fn dispatch(action: &str, window: &mut Window, cx: &mut App) -> bool {
    let Some((command, arg)) = runnable(action) else {
        return false;
    };

    let action = match (command.carry, arg) {
        (Some(carry), Some(arg)) => (carry.action)(arg.to_string()),

        _ => match cx.build_action(command.action_name, None) {
            Ok(action) => action,
            Err(_) => return false,
        },
    };

    // Window-wide commands land in the front workspace window. A press makes its own the front
    // one, so a view button shows the view where its picker found it.
    rox_panel_api::windows::note_activated(window.window_handle(), cx);
    window.dispatch_action(action, cx);
    true
}

pub fn global_commands() -> impl Iterator<Item = &'static Command> {
    COMMANDS
        .iter()
        .filter(|command| command.reach == Reach::Global)
}

pub fn dispatches(action: &str) -> bool {
    runnable(action).is_some()
}

/// Whether a stored action runs over and over while its button is held.
pub fn repeats(action: &str) -> bool {
    runnable(action).is_some_and(|(command, _)| command.repeats)
}

fn narrowed(scope: Option<&'static str>) -> bool {
    scope == PLAYBACK || scope == SEEK
}

/// A chord that types a character into a text field. A field binds none of them itself, so a
/// shortcut on one, anywhere above the field, takes the letter before the field sees it.
fn types(chord: &str) -> bool {
    let mut strokes = chord.split_whitespace();
    let (Some(stroke), None) = (strokes.next(), strokes.next()) else {
        return false;
    };
    let Ok(key) = Keystroke::parse(stroke) else {
        return false;
    };

    let m = key.modifiers;
    let plain = !(m.control || m.alt || m.platform || m.function);

    plain && (key.key == "space" || key.key.chars().count() == 1)
}

/// The context a chord is bound in: its scope, kept out of every text field when it types.
fn bound_context(chord: &str, scope: Option<&str>) -> Option<String> {
    match scope {
        Some(scope) if types(chord) => Some(format!("({scope}) && !Input")),
        scope => scope.map(str::to_string),
    }
}

const PICK_COLOR: &str = "pick_color";

/// The modifiers a chord is made of when it has no key. gpui parses one of those with its last
/// modifier as the key, which no press ever sends.
pub fn held_modifiers(chord: &str) -> Option<Modifiers> {
    let mut held = Modifiers::default();

    for part in chord.split('-') {
        match part {
            "ctrl" => held.control = true,

            "alt" => held.alt = true,

            "shift" => held.shift = true,

            "cmd" => held.platform = true,

            "fn" => held.function = true,

            _ => return None,
        }
    }

    // One alone goes down on the way to any other shortcut.
    (held.number_of_modifiers() > 1).then_some(held)
}

/// Those modifiers as the keymap file writes them.
pub fn held_chord(held: Modifiers) -> Option<String> {
    let parts = [
        (held.control, "ctrl"),
        (held.alt, "alt"),
        (held.shift, "shift"),
        (held.platform, "cmd"),
        (held.function, "fn"),
    ];
    let chord = parts
        .iter()
        .filter_map(|(down, name)| down.then_some(*name))
        .collect::<Vec<_>>()
        .join("-");

    held_modifiers(&chord).map(|_| chord)
}

fn modified(chord: &str) -> bool {
    chord
        .split_whitespace()
        .next()
        .and_then(|key| Keystroke::parse(key).ok())
        .is_some_and(|key| {
            let m = key.modifiers;
            m.control || m.alt || m.platform || m.function
        })
}

/// A command that runs only with its argument, over an action that holds it as `arg`.
macro_rules! carrying {
    ($id:literal, $label:expr, $group:expr, $action:ident, $takes:expr, $desc:expr) => {
        Command {
            takes: Some($takes),
            carry: Some(Carry {
                action: |arg| Box::new($action { arg }),
                bind: |keys, ctx, arg| KeyBinding::new(keys, $action { arg }, ctx),
            }),
            bare: false,
            ..command!(
                $id,
                $label,
                $group,
                WORKSPACE,
                &[],
                $action::default(),
                $desc
            )
        }
    };
}

macro_rules! command {
    // Must come first, or the shorter arm matches and swallows the reach.
    ($id:literal, $label:expr, $group:expr, $ctx:expr, $keys:expr, $action:expr, $desc:expr, $reach:expr) => {
        Command {
            id: $id,
            label_key: $label,
            description_key: $desc,
            group: $group,
            context: $ctx,
            defaults: $keys,
            reach: $reach,
            action_name: Action::name(&$action),
            build: |keys, ctx| KeyBinding::new(keys, $action, ctx),
            takes: None,
            carry: None,
            bare: true,
            repeats: false,
            yields: false,
        }
    };

    ($id:literal, $label:expr, $group:expr, $ctx:expr, $keys:expr, $action:expr, $desc:expr) => {
        command!(
            $id,
            $label,
            $group,
            $ctx,
            $keys,
            $action,
            $desc,
            Reach::Global
        )
    };
}

#[cfg(target_os = "macos")]
mod defaults {
    pub const SETTINGS: &[&str] = &["cmd-,", "ctrl-i"];
    pub const PANEL_SETTINGS: &[&str] = &["cmd-shift-,"];
    pub const STATS: &[&str] = &["cmd-shift-s"];
    pub const HEALTH: &[&str] = &["cmd-shift-h"];
    pub const POWER_SEARCH: &[&str] = &["cmd-shift-f"];
    pub const QUICK_PLAY: &[&str] = &["cmd-f"];
    pub const COMMAND_PALETTE: &[&str] = &["cmd-p"];
    pub const FOCUS_SEARCH: &[&str] = &["cmd-l"];
    pub const ZOOM_IN: &[&str] = &["cmd-=", "cmd-+"];
    pub const ZOOM_OUT: &[&str] = &["cmd--"];
    pub const ZOOM_RESET: &[&str] = &["cmd-0"];
    pub const POST_SHADER: &[&str] = &["cmd-shift-x"];
    pub const CLOSE_WINDOW: &[&str] = &["cmd-w"];
    pub const QUIT: &[&str] = &["cmd-q"];
    pub const NEW_WINDOW: &[&str] = &["cmd-n"];
    pub const TASKS: &[&str] = &["cmd-j"];
    pub const EQUALIZER: &[&str] = &["cmd-e"];
    pub const PRESET_PICKER: &[&str] = &["cmd-shift-v"];
    pub const NEXT_TRACK: &[&str] = &["cmd-right"];
    pub const PREVIOUS_TRACK: &[&str] = &["cmd-left"];
    pub const STOP: &[&str] = &["cmd-."];
    pub const GO_TO_TIME: &[&str] = &["cmd-g"];
    pub const AB_REPEAT: &[&str] = &["l", "cmd-shift-l"];
    pub const BOOKMARK: &[&str] = &["m"];
    pub const BOOKMARK_NAMED: &[&str] = &["shift-m"];
    pub const CUE: &[&str] = &["n"];
    pub const PREV_BOOKMARK: &[&str] = &["ctrl-shift-left"];
    pub const NEXT_BOOKMARK: &[&str] = &["ctrl-shift-right"];
    pub const PLAY_RANDOM: &[&str] = &["cmd-r"];
    pub const MUTE: &[&str] = &["cmd-shift-m"];
    pub const DESIGN_MODE: &[&str] = &["cmd-shift-d"];
    pub const PICK_COLOR: &[&str] = &["alt-shift-cmd"];
    pub const THEME: &[&str] = &["cmd-shift-t"];
    pub const CANVAS_UNDO: &[&str] = &["cmd-z"];
    pub const CANVAS_REDO: &[&str] = &["cmd-shift-z"];
    pub const PLAYLIST_CUT: &[&str] = &["cmd-x"];
    pub const PLAYLIST_PASTE: &[&str] = &["cmd-v"];
    pub const CANVAS_GROUP: &[&str] = &["cmd-g"];
    pub const CANVAS_UNGROUP: &[&str] = &["cmd-shift-g"];
    pub const CANVAS_SELECT_ALL: &[&str] = &["cmd-a"];
    pub const VIEW_BACK: &[&str] = &["cmd-["];
    pub const VIEW_FORWARD: &[&str] = &["cmd-]"];
}

#[cfg(not(target_os = "macos"))]
mod defaults {
    pub const SETTINGS: &[&str] = &["ctrl-,", "ctrl-i"];
    pub const PANEL_SETTINGS: &[&str] = &["ctrl-<"];
    pub const STATS: &[&str] = &["ctrl-shift-s"];
    pub const HEALTH: &[&str] = &["ctrl-shift-h"];
    pub const POWER_SEARCH: &[&str] = &["ctrl-shift-f"];
    pub const QUICK_PLAY: &[&str] = &["ctrl-f"];
    pub const COMMAND_PALETTE: &[&str] = &["ctrl-p"];
    pub const FOCUS_SEARCH: &[&str] = &["ctrl-l"];
    pub const ZOOM_IN: &[&str] = &["ctrl-=", "ctrl-+"];
    pub const ZOOM_OUT: &[&str] = &["ctrl--"];
    pub const ZOOM_RESET: &[&str] = &["ctrl-0"];
    pub const POST_SHADER: &[&str] = &["ctrl-shift-x"];
    pub const CLOSE_WINDOW: &[&str] = &["ctrl-w"];
    pub const QUIT: &[&str] = &["alt-f4"];
    pub const NEW_WINDOW: &[&str] = &["ctrl-n"];
    pub const TASKS: &[&str] = &["ctrl-j"];
    pub const EQUALIZER: &[&str] = &["ctrl-e"];
    pub const PRESET_PICKER: &[&str] = &["ctrl-shift-v"];
    pub const NEXT_TRACK: &[&str] = &["ctrl-right"];
    pub const PREVIOUS_TRACK: &[&str] = &["ctrl-left"];
    pub const STOP: &[&str] = &["ctrl-."];
    pub const GO_TO_TIME: &[&str] = &["ctrl-g"];
    pub const AB_REPEAT: &[&str] = &["l", "ctrl-shift-l"];
    pub const BOOKMARK: &[&str] = &["m"];
    pub const BOOKMARK_NAMED: &[&str] = &["shift-m"];
    pub const CUE: &[&str] = &["n"];
    pub const PREV_BOOKMARK: &[&str] = &["ctrl-shift-left"];
    pub const NEXT_BOOKMARK: &[&str] = &["ctrl-shift-right"];
    pub const PLAY_RANDOM: &[&str] = &["ctrl-r"];
    pub const MUTE: &[&str] = &["ctrl-shift-m"];
    pub const DESIGN_MODE: &[&str] = &["ctrl-shift-d"];
    pub const PICK_COLOR: &[&str] = &["ctrl-alt-shift"];
    pub const THEME: &[&str] = &["ctrl-shift-t"];
    pub const CANVAS_UNDO: &[&str] = &["ctrl-z"];
    pub const CANVAS_REDO: &[&str] = &["ctrl-shift-z", "ctrl-y"];
    pub const PLAYLIST_CUT: &[&str] = &["ctrl-x"];
    pub const PLAYLIST_PASTE: &[&str] = &["ctrl-v"];
    pub const CANVAS_GROUP: &[&str] = &["ctrl-g"];
    pub const CANVAS_UNGROUP: &[&str] = &["ctrl-shift-g"];
    pub const CANVAS_SELECT_ALL: &[&str] = &["ctrl-a"];
    pub const VIEW_BACK: &[&str] = &["alt-left"];
    pub const VIEW_FORWARD: &[&str] = &["alt-right"];
}

pub static COMMANDS: LazyLock<Vec<Command>> = LazyLock::new(|| {
    let mut commands = vec![
        command!(
            "toggle_playback",
            "keymap-toggle-playback",
            Group::Playback,
            PLAYBACK,
            &["space"],
            TogglePlayback,
            "keymap-toggle-playback.description"
        ),
        command!(
            "seek_backward",
            "keymap-seek-backward",
            Group::Playback,
            SEEK,
            &["left"],
            SeekBackward,
            "keymap-seek-backward.description"
        )
        .repeating(),
        command!(
            "seek_forward",
            "keymap-seek-forward",
            Group::Playback,
            SEEK,
            &["right"],
            SeekForward,
            "keymap-seek-forward.description"
        )
        .repeating(),
        command!(
            "step_backward",
            "keymap-step-backward",
            Group::Playback,
            SEEK,
            &[","],
            StepBackward,
            "keymap-step-backward.description"
        )
        .repeating(),
        command!(
            "step_forward",
            "keymap-step-forward",
            Group::Playback,
            SEEK,
            &["."],
            StepForward,
            "keymap-step-forward.description"
        )
        .repeating(),
        command!(
            "go_to_time",
            "keymap-go-to-time",
            Group::Playback,
            WORKSPACE,
            defaults::GO_TO_TIME,
            OpenGoTo,
            "keymap-go-to-time.description"
        ),
        command!(
            "stop_playback",
            "keymap-stop-playback",
            Group::Playback,
            WORKSPACE,
            defaults::STOP,
            StopPlayback,
            "keymap-stop-playback.description"
        ),
        command!(
            "ab_repeat",
            "keymap-ab-repeat",
            Group::Playback,
            PLAYBACK,
            defaults::AB_REPEAT,
            AbRepeat,
            "keymap-ab-repeat.description"
        ),
        command!(
            "ab_clear",
            "keymap-ab-clear",
            Group::Playback,
            WORKSPACE,
            &[],
            AbClear,
            "keymap-ab-clear.description"
        ),
        command!(
            "bookmark",
            "keymap-bookmark",
            Group::Playback,
            PLAYBACK,
            defaults::BOOKMARK,
            AddBookmark,
            "keymap-bookmark.description"
        ),
        command!(
            "bookmark_named",
            "keymap-bookmark-named",
            Group::Playback,
            PLAYBACK,
            defaults::BOOKMARK_NAMED,
            AddNamedBookmark,
            "keymap-bookmark-named.description"
        ),
        command!(
            "prev_bookmark",
            "keymap-prev-bookmark",
            Group::Playback,
            WORKSPACE,
            defaults::PREV_BOOKMARK,
            PrevBookmark,
            "keymap-prev-bookmark.description"
        ),
        command!(
            "next_bookmark",
            "keymap-next-bookmark",
            Group::Playback,
            WORKSPACE,
            defaults::NEXT_BOOKMARK,
            NextBookmark,
            "keymap-next-bookmark.description"
        ),
        command!(
            "cue",
            "keymap-cue",
            Group::Playback,
            PLAYBACK,
            defaults::CUE,
            Cue,
            "keymap-cue.description"
        ),
        command!(
            "cue_prev",
            "keymap-cue-prev",
            Group::Playback,
            WORKSPACE,
            &[],
            CuePrev,
            "keymap-cue-prev.description"
        ),
        command!(
            "cue_next",
            "keymap-cue-next",
            Group::Playback,
            WORKSPACE,
            &[],
            CueNext,
            "keymap-cue-next.description"
        ),
        command!(
            "cue_clear",
            "keymap-cue-clear",
            Group::Playback,
            WORKSPACE,
            &[],
            CueClear,
            "keymap-cue-clear.description"
        ),
        command!(
            "next_track",
            "keymap-next-track",
            Group::Playback,
            WORKSPACE,
            defaults::NEXT_TRACK,
            NextTrack,
            "keymap-next-track.description"
        ),
        command!(
            "previous_track",
            "keymap-previous-track",
            Group::Playback,
            WORKSPACE,
            defaults::PREVIOUS_TRACK,
            PreviousTrack,
            "keymap-previous-track.description"
        ),
        command!(
            "play_random",
            "keymap-play-random",
            Group::Playback,
            WORKSPACE,
            defaults::PLAY_RANDOM,
            PlayRandom,
            "keymap-play-random.description"
        ),
        command!(
            "play_similar",
            "keymap-play-similar",
            Group::Playback,
            WORKSPACE,
            &[],
            PlaySimilar,
            "keymap-play-similar.description"
        ),
        command!(
            "toggle_mute",
            "keymap-toggle-mute",
            Group::Playback,
            WORKSPACE,
            defaults::MUTE,
            ToggleMute,
            "keymap-toggle-mute.description"
        ),
        command!(
            "toggle_shuffle",
            "keymap-toggle-shuffle",
            Group::Playback,
            WORKSPACE,
            &[],
            ToggleShuffle,
            "keymap-toggle-shuffle.description"
        ),
        command!(
            "cycle_shuffle_mode",
            "keymap-cycle-shuffle-mode",
            Group::Playback,
            WORKSPACE,
            &[],
            CycleShuffleMode,
            "keymap-cycle-shuffle-mode.description"
        ),
        command!(
            "toggle_keep_groupings",
            "keymap-toggle-keep-groupings",
            Group::Playback,
            WORKSPACE,
            &[],
            ToggleKeepGroupings,
            "keymap-toggle-keep-groupings.description"
        ),
        command!(
            "cycle_loop",
            "keymap-cycle-loop",
            Group::Playback,
            WORKSPACE,
            &[],
            CycleLoop,
            "keymap-cycle-loop.description"
        ),
        command!(
            "toggle_stop_after",
            "keymap-toggle-stop-after",
            Group::Playback,
            WORKSPACE,
            &[],
            ToggleStopAfter,
            "keymap-toggle-stop-after.description"
        ),
        command!(
            "toggle_continuation",
            "keymap-toggle-continuation",
            Group::Playback,
            WORKSPACE,
            &[],
            ToggleContinuation,
            "keymap-toggle-continuation.description"
        ),
        carrying!(
            "shuffle_by",
            "keymap-shuffle-by",
            Group::Playback,
            ShuffleBy,
            Takes::ShuffleOrder,
            "keymap-shuffle-by.description"
        ),
        carrying!(
            "sleep_timer",
            "keymap-sleep-timer",
            Group::Playback,
            SleepTimer,
            Takes::Minutes,
            "keymap-sleep-timer.description"
        ),
        command!(
            "sleep_off",
            "keymap-sleep-off",
            Group::Playback,
            WORKSPACE,
            &[],
            SleepOff,
            "keymap-sleep-off.description"
        ),
        command!(
            "undo_queue",
            "keymap-undo-queue",
            Group::Playback,
            WORKSPACE,
            &[],
            UndoQueue,
            "keymap-undo-queue.description"
        ),
        command!(
            "clear_queue",
            "keymap-clear-queue",
            Group::Playback,
            WORKSPACE,
            &[],
            ClearQueue,
            "keymap-clear-queue.description"
        ),
        command!(
            "toggle_favourite",
            "keymap-toggle-favourite",
            Group::Playback,
            WORKSPACE,
            &[],
            ToggleFavourite,
            "keymap-toggle-favourite.description"
        ),
        command!(
            "volume_up",
            "keymap-volume-up",
            Group::Playback,
            WORKSPACE,
            &[],
            VolumeUp,
            "keymap-volume-up.description"
        )
        .repeating(),
        command!(
            "volume_down",
            "keymap-volume-down",
            Group::Playback,
            WORKSPACE,
            &[],
            VolumeDown,
            "keymap-volume-down.description"
        )
        .repeating(),
        command!(
            "toggle_crossfade",
            "keymap-toggle-crossfade",
            Group::Playback,
            WORKSPACE,
            &[],
            ToggleCrossfade,
            "keymap-toggle-crossfade.description"
        ),
        command!(
            "toggle_crossfade_albums",
            "keymap-toggle-crossfade-albums",
            Group::Playback,
            WORKSPACE,
            &[],
            ToggleCrossfadeAlbums,
            "keymap-toggle-crossfade-albums.description"
        ),
        command!(
            "toggle_speed",
            "keymap-toggle-speed",
            Group::Playback,
            WORKSPACE,
            &[],
            ToggleSpeed,
            "keymap-toggle-speed.description"
        ),
        command!(
            "speed_up",
            "keymap-speed-up",
            Group::Playback,
            WORKSPACE,
            &[],
            SpeedUp,
            "keymap-speed-up.description"
        )
        .repeating(),
        command!(
            "speed_down",
            "keymap-speed-down",
            Group::Playback,
            WORKSPACE,
            &[],
            SpeedDown,
            "keymap-speed-down.description"
        )
        .repeating(),
        Command {
            id: SET_SPEED,
            label_key: "keymap-set-speed",
            description_key: "keymap-set-speed.description",
            group: Group::Playback,
            context: WORKSPACE,
            defaults: &[],
            reach: Reach::Global,
            action_name: Action::name(&SetSpeed::default()),
            build: |keys, ctx| KeyBinding::new(keys, SetSpeed::default(), ctx),
            takes: Some(Takes::Speed),
            carry: Some(Carry {
                action: |speed| Box::new(SetSpeed { speed }),
                bind: |keys, ctx, speed| KeyBinding::new(keys, SetSpeed { speed }, ctx),
            }),
            bare: false,
            repeats: false,
            yields: false,
        },
        command!(
            "nightcore",
            "keymap-nightcore",
            Group::Playback,
            WORKSPACE,
            &[],
            Nightcore,
            "keymap-nightcore.description"
        ),
        command!(
            "daycore",
            "keymap-daycore",
            Group::Playback,
            WORKSPACE,
            &[],
            Daycore,
            "keymap-daycore.description"
        ),
        command!(
            "normal_speed",
            "keymap-normal-speed",
            Group::Playback,
            WORKSPACE,
            &[],
            NormalSpeed,
            "keymap-normal-speed.description"
        ),
        command!(
            "toggle_keep_pitch",
            "keymap-toggle-keep-pitch",
            Group::Playback,
            WORKSPACE,
            &[],
            ToggleKeepPitch,
            "keymap-toggle-keep-pitch.description"
        ),
        command!(
            "pitch_up",
            "keymap-pitch-up",
            Group::Playback,
            WORKSPACE,
            &[],
            PitchUp,
            "keymap-pitch-up.description"
        )
        .repeating(),
        command!(
            "pitch_down",
            "keymap-pitch-down",
            Group::Playback,
            WORKSPACE,
            &[],
            PitchDown,
            "keymap-pitch-down.description"
        )
        .repeating(),
        command!(
            "reset_pitch",
            "keymap-reset-pitch",
            Group::Playback,
            WORKSPACE,
            &[],
            ResetPitch,
            "keymap-reset-pitch.description"
        ),
        carrying!(
            "set_pitch",
            "keymap-set-pitch",
            Group::Playback,
            SetPitch,
            Takes::Pitch,
            "keymap-set-pitch.description"
        ),
        carrying!(
            "set_volume",
            "keymap-set-volume",
            Group::Playback,
            SetVolume,
            Takes::Volume,
            "keymap-set-volume.description"
        ),
        carrying!(
            "eq_preset",
            "keymap-eq-preset",
            Group::Playback,
            EqPreset,
            Takes::EqPreset,
            "keymap-eq-preset.description"
        ),
        carrying!(
            "output_device",
            "keymap-output-device",
            Group::Playback,
            OutputDevice,
            Takes::OutputDevice,
            "keymap-output-device.description"
        ),
        carrying!(
            "play_playlist",
            "keymap-play-playlist",
            Group::Playback,
            PlayPlaylist,
            Takes::Playlist,
            "keymap-play-playlist.description"
        ),
        carrying!(
            "play_genre",
            "keymap-play-genre",
            Group::Playback,
            PlayGenre,
            Takes::Genre,
            "keymap-play-genre.description"
        ),
        command!(
            "restart_track",
            "keymap-restart-track",
            Group::Playback,
            WORKSPACE,
            &[],
            RestartTrack,
            "keymap-restart-track.description"
        ),
        command!(
            "cycle_replaygain_mode",
            "keymap-cycle-replaygain-mode",
            Group::Playback,
            WORKSPACE,
            &[],
            CycleReplayGainMode,
            "keymap-cycle-replaygain-mode.description"
        ),
        command!(
            "toggle_exclusive_output",
            "keymap-toggle-exclusive-output",
            Group::Playback,
            WORKSPACE,
            &[],
            ToggleExclusiveOutput,
            "keymap-toggle-exclusive-output.description"
        ),
        command!(
            "toggle_eq",
            "keymap-toggle-eq",
            Group::Playback,
            WORKSPACE,
            &[],
            ToggleEq,
            "keymap-toggle-eq.description"
        ),
        command!(
            "flatten_eq",
            "keymap-flatten-eq",
            Group::Playback,
            WORKSPACE,
            &[],
            FlattenEq,
            "keymap-flatten-eq.description"
        ),
        command!(
            "toggle_scrobbling",
            "keymap-toggle-scrobbling",
            Group::Playback,
            WORKSPACE,
            &[],
            ToggleScrobbling,
            "keymap-toggle-scrobbling.description"
        ),
        command!(
            "toggle_discord",
            "keymap-toggle-discord",
            Group::Playback,
            WORKSPACE,
            &[],
            ToggleDiscord,
            "keymap-toggle-discord.description"
        ),
        command!(
            "toggle_broadcast",
            "keymap-toggle-broadcast",
            Group::Playback,
            WORKSPACE,
            &[],
            ToggleBroadcast,
            "keymap-toggle-broadcast.description"
        ),
        command!(
            "toggle_capture",
            "keymap-toggle-capture",
            Group::Playback,
            WORKSPACE,
            &[],
            ToggleCapture,
            "keymap-toggle-capture.description"
        ),
        command!(
            "rename_track",
            "keymap-rename-track",
            Group::Library,
            PLAYBACK,
            &["f2"],
            RenameTrack,
            "keymap-rename-track.description"
        ),
        command!(
            "trash_selection",
            "keymap-trash-selection",
            Group::Library,
            PLAYBACK,
            &[],
            TrashSelection,
            "keymap-trash-selection.description"
        ),
        command!(
            "edit_playing_tags",
            "keymap-edit-playing-tags",
            Group::Library,
            WORKSPACE,
            &[],
            EditPlayingTags,
            "keymap-edit-playing-tags.description"
        ),
        carrying!(
            "rate_playing",
            "keymap-rate-playing",
            Group::Library,
            RatePlaying,
            Takes::Rating,
            "keymap-rate-playing.description"
        ),
        carrying!(
            "add_playing_to_playlist",
            "keymap-add-playing-to-playlist",
            Group::Library,
            AddPlayingToPlaylist,
            Takes::OwnPlaylist,
            "keymap-add-playing-to-playlist.description"
        ),
        command!(
            "copy_playing",
            "keymap-copy-playing",
            Group::Library,
            WORKSPACE,
            &[],
            CopyPlaying,
            "keymap-copy-playing.description"
        ),
        command!(
            "reveal_playing",
            "keymap-reveal-playing",
            Group::Library,
            WORKSPACE,
            &[],
            RevealPlaying,
            "keymap-reveal-playing.description"
        ),
        command!(
            "edit_tags",
            "keymap-edit-tags",
            Group::Library,
            PLAYBACK,
            &["alt-enter"],
            EditTags,
            "keymap-edit-tags.description"
        ),
        command!(
            "play_next",
            "keymap-play-next",
            Group::Library,
            PLAYBACK,
            &[],
            PlayNext,
            "keymap-play-next.description"
        ),
        command!(
            "add_to_queue",
            "keymap-add-to-queue",
            Group::Library,
            PLAYBACK,
            &[],
            AddToQueue,
            "keymap-add-to-queue.description"
        ),
        command!(
            "rescan_library",
            "keymap-rescan-library",
            Group::Library,
            WORKSPACE,
            &[],
            RescanLibrary,
            "keymap-rescan-library.description"
        ),
        command!(
            "toggle_watch_folders",
            "keymap-toggle-watch-folders",
            Group::Library,
            WORKSPACE,
            &[],
            ToggleWatchFolders,
            "keymap-toggle-watch-folders.description"
        ),
        command!(
            "abort_scan",
            "keymap-abort-scan",
            Group::Library,
            WORKSPACE,
            &[],
            AbortScan,
            "keymap-abort-scan.description"
        ),
        command!(
            "measure_replaygain",
            "keymap-measure-replaygain",
            Group::Library,
            WORKSPACE,
            &[],
            MeasureReplayGain,
            "keymap-measure-replaygain.description"
        ),
        command!(
            "analyze_tempo",
            "keymap-analyze-tempo",
            Group::Library,
            WORKSPACE,
            &[],
            AnalyzeTempo,
            "keymap-analyze-tempo.description"
        ),
        command!(
            "build_acoustic",
            "keymap-build-acoustic",
            Group::Library,
            WORKSPACE,
            &[],
            BuildAcoustic,
            "keymap-build-acoustic.description"
        ),
        command!(
            "fill_sort_names",
            "keymap-fill-sort-names",
            Group::Library,
            WORKSPACE,
            &[],
            FillSortNames,
            "keymap-fill-sort-names.description"
        ),
        command!(
            "romanize_library",
            "keymap-romanize-library",
            Group::Library,
            WORKSPACE,
            &[],
            RomanizeLibrary,
            "keymap-romanize-library.description"
        ),
        command!(
            "download_lyrics",
            "keymap-download-lyrics",
            Group::Library,
            WORKSPACE,
            &[],
            DownloadLyrics,
            "keymap-download-lyrics.description"
        ),
        command!(
            "find_duplicates",
            "keymap-find-duplicates",
            Group::Library,
            WORKSPACE,
            &[],
            FindDuplicates,
            "keymap-find-duplicates.description"
        ),
        command!(
            "tag_genres",
            "keymap-tag-genres",
            Group::Library,
            WORKSPACE,
            &[],
            TagGenres,
            "keymap-tag-genres.description"
        ),
        command!(
            "open_health",
            "keymap-open-health",
            Group::Library,
            WORKSPACE,
            defaults::HEALTH,
            OpenHealth,
            "keymap-open-health.description"
        ),
        command!(
            "open_power_search",
            "keymap-open-power-search",
            Group::Library,
            WORKSPACE,
            defaults::POWER_SEARCH,
            OpenPowerSearch,
            "keymap-open-power-search.description"
        ),
        command!(
            "type_ahead_next",
            "keymap-type-ahead-next",
            Group::Browsing,
            TYPE_AHEAD,
            &["tab"],
            TypeAheadNext,
            "keymap-type-ahead-next.description",
            Reach::Panel
        ),
        command!(
            "type_ahead_prev",
            "keymap-type-ahead-prev",
            Group::Browsing,
            TYPE_AHEAD,
            &["shift-tab"],
            TypeAheadPrev,
            "keymap-type-ahead-prev.description",
            Reach::Panel
        ),
        command!(
            "next_tab",
            "keymap-next-tab",
            Group::Browsing,
            WORKSPACE,
            &["ctrl-tab"],
            NextTab,
            "keymap-next-tab.description",
            Reach::Panel
        ),
        command!(
            "prev_tab",
            "keymap-prev-tab",
            Group::Browsing,
            WORKSPACE,
            &["ctrl-shift-tab"],
            PrevTab,
            "keymap-prev-tab.description",
            Reach::Panel
        ),
        command!(
            "close_panel",
            "keymap-close-panel",
            Group::Browsing,
            WORKSPACE,
            &[],
            ClosePanelAction,
            "keymap-close-panel.description",
            Reach::Panel
        ),
        command!(
            "reopen_closed_panel",
            "keymap-reopen-closed-panel",
            Group::Browsing,
            REOPEN,
            defaults::CANVAS_UNDO,
            ReopenClosedPanel,
            "keymap-reopen-closed-panel.description"
        ),
        command!(
            "jump_to_playing",
            "keymap-jump-to-playing",
            Group::Browsing,
            PLAYBACK,
            &[],
            JumpToPlaying,
            "keymap-jump-to-playing.description"
        )
        .taking(
            Takes::View,
            Carry {
                action: |view| Box::new(JumpToPlayingIn { view }),
                bind: |keys, ctx, view| KeyBinding::new(keys, JumpToPlayingIn { view }, ctx),
            },
        ),
        command!(
            "show_playing_album",
            "keymap-show-playing-album",
            Group::Browsing,
            WORKSPACE,
            &[],
            ShowPlayingAlbum,
            "keymap-show-playing-album.description"
        ),
        command!(
            "show_playing_artist",
            "keymap-show-playing-artist",
            Group::Browsing,
            WORKSPACE,
            &[],
            ShowPlayingArtist,
            "keymap-show-playing-artist.description"
        ),
        command!(
            "pick_order",
            "keymap-pick-order",
            Group::Browsing,
            PLAYBACK,
            &[],
            PickOrder,
            "keymap-pick-order.description"
        ),
        command!(
            "new_window",
            "keymap-new-window",
            Group::Windows,
            WORKSPACE,
            defaults::NEW_WINDOW,
            NewWindow,
            "keymap-new-window.description"
        ),
        command!(
            "new_empty_window",
            "keymap-new-empty-window",
            Group::Windows,
            WORKSPACE,
            &[],
            NewEmptyWindow,
            "keymap-new-empty-window.description"
        ),
        command!(
            "open_tasks",
            "keymap-open-tasks",
            Group::Windows,
            WORKSPACE,
            defaults::TASKS,
            OpenTasks,
            "keymap-open-tasks.description"
        ),
        command!(
            "open_addons",
            "keymap-open-addons",
            Group::Windows,
            WORKSPACE,
            &[],
            OpenAddons,
            "keymap-open-addons.description"
        ),
        carrying!(
            "open_settings_page",
            "keymap-open-settings-page",
            Group::Windows,
            OpenSettingsPage,
            Takes::SettingsPage,
            "keymap-open-settings-page.description"
        ),
        carrying!(
            "open_workspace",
            "keymap-open-workspace",
            Group::Windows,
            OpenWorkspace,
            Takes::Workspace,
            "keymap-open-workspace.description"
        ),
        command!(
            "browse_workspaces",
            "keymap-browse-workspaces",
            Group::Windows,
            WORKSPACE,
            &[],
            BrowseWorkspaces,
            "keymap-browse-workspaces.description"
        ),
        command!(
            "open_equalizer",
            "keymap-open-equalizer",
            Group::Windows,
            WORKSPACE,
            defaults::EQUALIZER,
            OpenEqualizer,
            "keymap-open-equalizer.description"
        ),
        command!(
            "open_preset_picker",
            "keymap-open-preset-picker",
            Group::Windows,
            WORKSPACE,
            defaults::PRESET_PICKER,
            OpenPresetPicker,
            "keymap-open-preset-picker.description"
        ),
        command!(
            "open_console",
            "keymap-open-console",
            Group::Windows,
            WORKSPACE,
            &["f12"],
            OpenConsole,
            "keymap-open-console.description"
        ),
        command!(
            "open_welcome",
            "keymap-open-welcome",
            Group::Windows,
            WORKSPACE,
            &["f1"],
            OpenWelcome,
            "keymap-open-welcome.description"
        ),
        command!(
            "open_about",
            "keymap-open-about",
            Group::Windows,
            WORKSPACE,
            &["shift-f1"],
            OpenAbout,
            "keymap-open-about.description"
        ),
        command!(
            "report_issue",
            "keymap-report-issue",
            Group::Windows,
            WORKSPACE,
            &[],
            ReportIssue,
            "keymap-report-issue.description"
        ),
        command!(
            "open_chat",
            "keymap-open-chat",
            Group::Windows,
            WORKSPACE,
            &[],
            OpenChat,
            "keymap-open-chat.description"
        ),
        command!(
            "open_discord",
            "keymap-open-discord",
            Group::Windows,
            WORKSPACE,
            &[],
            OpenDiscord,
            "keymap-open-discord.description"
        ),
        command!(
            "open_settings",
            "keymap-open-settings",
            Group::Windows,
            WORKSPACE,
            defaults::SETTINGS,
            OpenSettings,
            "keymap-open-settings.description"
        ),
        command!(
            "open_panel_settings",
            "keymap-open-panel-settings",
            Group::Windows,
            WORKSPACE,
            defaults::PANEL_SETTINGS,
            OpenPanelSettings,
            "keymap-open-panel-settings.description",
            Reach::Panel
        ),
        command!(
            "open_stats",
            "keymap-open-stats",
            Group::Windows,
            WORKSPACE,
            defaults::STATS,
            OpenStats,
            "keymap-open-stats.description"
        ),
        command!(
            "open_recap",
            "keymap-open-recap",
            Group::Windows,
            WORKSPACE,
            &[],
            OpenRecap,
            "keymap-open-recap.description"
        ),
        command!(
            "export_listens",
            "keymap-export-listens",
            Group::Library,
            WORKSPACE,
            &[],
            ExportListens,
            "keymap-export-listens.description"
        ),
        command!(
            "open_quick_play",
            "keymap-open-quick-play",
            Group::Library,
            WORKSPACE,
            defaults::QUICK_PLAY,
            OpenQuickPlay,
            "keymap-open-quick-play.description"
        ),
        command!(
            "open_command_palette",
            "keymap-open-command-palette",
            Group::Library,
            WORKSPACE,
            defaults::COMMAND_PALETTE,
            OpenCommandPalette,
            "keymap-open-command-palette.description"
        )
        .yielding(),
        command!(
            "open_signals",
            "keymap-open-signals",
            Group::Windows,
            WORKSPACE,
            &[],
            OpenSignals,
            "keymap-open-signals.description"
        ),
        command!(
            "open_composition",
            "keymap-open-composition",
            Group::Windows,
            WORKSPACE,
            &[],
            OpenComposition,
            "keymap-open-composition.description"
        ),
        command!(
            "import_workspace",
            "keymap-import-workspace",
            Group::Windows,
            WORKSPACE,
            &[],
            ImportWorkspace,
            "keymap-import-workspace.description"
        ),
        command!(
            "save_layout",
            "keymap-save-layout",
            Group::Windows,
            WORKSPACE,
            &[],
            SaveLayout,
            "keymap-save-layout.description"
        ),
        command!(
            "save_workspace",
            "keymap-save-workspace",
            Group::Windows,
            WORKSPACE,
            &[],
            SaveWorkspace,
            "keymap-save-workspace.description"
        ),
        command!(
            "toggle_quit_to_tray",
            "keymap-toggle-quit-to-tray",
            Group::Windows,
            WORKSPACE,
            &[],
            ToggleQuitToTray,
            "keymap-toggle-quit-to-tray.description"
        ),
        command!(
            "close_window",
            "keymap-close-window",
            Group::Windows,
            None,
            defaults::CLOSE_WINDOW,
            CloseWindow,
            "keymap-close-window.description"
        ),
        command!(
            "quit",
            "keymap-quit",
            Group::Windows,
            None,
            defaults::QUIT,
            Quit,
            "keymap-quit.description"
        ),
        command!(
            "focus_search",
            "keymap-focus-search",
            Group::View,
            WORKSPACE,
            defaults::FOCUS_SEARCH,
            FocusSearch,
            "keymap-focus-search.description"
        ),
        command!(
            "toggle_zoom",
            "keymap-toggle-zoom",
            Group::View,
            WORKSPACE,
            &["shift-escape"],
            ToggleZoom,
            "keymap-toggle-zoom.description",
            Reach::Panel
        ),
        command!(
            "increase_font_size",
            "keymap-increase-font-size",
            Group::View,
            None,
            defaults::ZOOM_IN,
            IncreaseFontSize,
            "keymap-increase-font-size.description"
        ),
        command!(
            "decrease_font_size",
            "keymap-decrease-font-size",
            Group::View,
            None,
            defaults::ZOOM_OUT,
            DecreaseFontSize,
            "keymap-decrease-font-size.description"
        ),
        command!(
            "reset_font_size",
            "keymap-reset-font-size",
            Group::View,
            None,
            defaults::ZOOM_RESET,
            ResetFontSize,
            "keymap-reset-font-size.description"
        ),
        command!(
            "toggle_post_shader",
            "keymap-toggle-post-shader",
            Group::View,
            None,
            defaults::POST_SHADER,
            TogglePostShader,
            "keymap-toggle-post-shader.description"
        ),
        command!(
            "toggle_backdrop_shader",
            "keymap-toggle-backdrop-shader",
            Group::View,
            WORKSPACE,
            &[],
            ToggleBackdropShader,
            "keymap-toggle-backdrop-shader.description"
        ),
        command!(
            "toggle_backdrop_all_windows",
            "keymap-toggle-backdrop-all-windows",
            Group::View,
            WORKSPACE,
            &[],
            ToggleBackdropAllWindows,
            "keymap-toggle-backdrop-all-windows.description"
        ),
        carrying!(
            "set_theme",
            "keymap-set-theme",
            Group::View,
            SetTheme,
            Takes::Theme,
            "keymap-set-theme.description"
        ),
        command!(
            "toggle_theme",
            "keymap-toggle-theme",
            Group::View,
            None,
            defaults::THEME,
            ToggleTheme,
            "keymap-toggle-theme.description"
        ),
        command!(
            "toggle_design_mode",
            "keymap-toggle-design-mode",
            Group::View,
            WORKSPACE,
            defaults::DESIGN_MODE,
            ToggleDesignMode,
            "keymap-toggle-design-mode.description"
        ),
        command!(
            "pick_color",
            "keymap-pick-color",
            Group::View,
            WORKSPACE,
            defaults::PICK_COLOR,
            PickColor,
            "keymap-pick-color.description",
            Reach::Panel
        ),
        command!(
            "convert_layout_to_canvas",
            "keymap-convert-layout-to-canvas",
            Group::View,
            WORKSPACE,
            &[],
            ConvertLayoutToCanvas,
            "keymap-convert-layout-to-canvas.description"
        ),
        command!(
            "toggle_resize_lock",
            "keymap-toggle-resize-lock",
            Group::View,
            WORKSPACE,
            &[],
            ToggleResizeLock,
            "keymap-toggle-resize-lock.description"
        ),
        command!(
            "toggle_menubar",
            "keymap-toggle-menubar",
            Group::View,
            WORKSPACE,
            &[],
            ToggleMenubar,
            "keymap-toggle-menubar.description"
        ),
        command!(
            "toggle_decorations",
            "keymap-toggle-decorations",
            Group::View,
            WORKSPACE,
            &[],
            ToggleDecorations,
            "keymap-toggle-decorations.description"
        ),
        command!(
            "toggle_art_theming",
            "keymap-toggle-art-theming",
            Group::View,
            WORKSPACE,
            &[],
            ToggleArtTheming,
            "keymap-toggle-art-theming.description"
        ),
        command!(
            "toggle_art_tint",
            "keymap-toggle-art-tint",
            Group::View,
            WORKSPACE,
            &[],
            ToggleArtTint,
            "keymap-toggle-art-tint.description"
        ),
        command!(
            "toggle_double_size",
            "keymap-toggle-double-size",
            Group::View,
            WORKSPACE,
            &[],
            ToggleDoubleSize,
            "keymap-toggle-double-size.description"
        ),
        command!(
            "toggle_seams",
            "keymap-toggle-seams",
            Group::View,
            WORKSPACE,
            &[],
            ToggleSeams,
            "keymap-toggle-seams.description"
        ),
        command!(
            "toggle_readings",
            "keymap-toggle-readings",
            Group::View,
            WORKSPACE,
            &[],
            ToggleReadings,
            "keymap-toggle-readings.description"
        ),
        command!(
            "toggle_milkdrop_backdrop",
            "keymap-toggle-milkdrop-backdrop",
            Group::View,
            WORKSPACE,
            &[],
            ToggleMilkdropBackdrop,
            "keymap-toggle-milkdrop-backdrop.description"
        ),
        command!(
            "toggle_milkdrop_hard_cuts",
            "keymap-toggle-milkdrop-hard-cuts",
            Group::View,
            WORKSPACE,
            &[],
            ToggleMilkdropHardCuts,
            "keymap-toggle-milkdrop-hard-cuts.description"
        ),
        command!(
            "random_milkdrop_preset",
            "keymap-random-milkdrop-preset",
            Group::View,
            WORKSPACE,
            &[],
            RandomMilkdropPreset,
            "keymap-random-milkdrop-preset.description"
        ),
        command!(
            "toggle_milkdrop_lock",
            "keymap-toggle-milkdrop-lock",
            Group::View,
            WORKSPACE,
            &[],
            ToggleMilkdropLock,
            "keymap-toggle-milkdrop-lock.description"
        ),
        command!(
            "toggle_mini",
            "keymap-toggle-mini",
            Group::View,
            WORKSPACE,
            &[],
            ToggleMini,
            "keymap-toggle-mini.description"
        ),
        Command {
            id: "switch_layout",
            label_key: "keymap-switch-layout",
            description_key: "keymap-switch-layout.description",
            group: Group::View,
            context: WORKSPACE,
            defaults: &[],
            reach: Reach::Global,
            action_name: Action::name(&SwitchLayout::default()),
            build: |keys, ctx| KeyBinding::new(keys, SwitchLayout::default(), ctx),
            takes: Some(Takes::Layout),
            carry: Some(Carry {
                action: |name| Box::new(SwitchLayout { name }),
                bind: |keys, ctx, name| KeyBinding::new(keys, SwitchLayout { name }, ctx),
            }),
            bare: false,
            repeats: false,
            yields: false,
        },
        command!(
            "view_back",
            "keymap-view-back",
            Group::View,
            WORKSPACE,
            defaults::VIEW_BACK,
            ViewBack,
            "keymap-view-back.description"
        ),
        command!(
            "view_forward",
            "keymap-view-forward",
            Group::View,
            WORKSPACE,
            defaults::VIEW_FORWARD,
            ViewForward,
            "keymap-view-forward.description"
        ),
        command!(
            "next_view",
            "keymap-next-view",
            Group::View,
            WORKSPACE,
            &[],
            NextView,
            "keymap-next-view.description"
        ),
        command!(
            "prev_view",
            "keymap-prev-view",
            Group::View,
            WORKSPACE,
            &[],
            PrevView,
            "keymap-prev-view.description"
        ),
        command!(
            "toggle_navigation_fold",
            "keymap-toggle-navigation-fold",
            Group::View,
            WORKSPACE,
            &[],
            ToggleNavigationFold,
            "keymap-toggle-navigation-fold.description"
        ),
        Command {
            id: "show_view",
            label_key: "keymap-show-view",
            description_key: "keymap-show-view.description",
            group: Group::View,
            context: WORKSPACE,
            defaults: &[],
            reach: Reach::Global,
            action_name: Action::name(&ShowView::default()),
            build: |keys, ctx| KeyBinding::new(keys, ShowView::default(), ctx),
            takes: Some(Takes::View),
            carry: Some(Carry {
                action: |name| Box::new(ShowView { name }),
                bind: |keys, ctx, name| KeyBinding::new(keys, ShowView { name }, ctx),
            }),
            bare: false,
            repeats: false,
            yields: false,
        },
        Command {
            id: "run_plugin_action",
            label_key: "keymap-run-plugin-action",
            description_key: "keymap-run-plugin-action.description",
            group: Group::Library,
            context: WORKSPACE,
            defaults: &[],
            reach: Reach::Global,
            action_name: Action::name(&RunPluginAction::default()),
            build: |keys, ctx| KeyBinding::new(keys, RunPluginAction::default(), ctx),
            takes: Some(Takes::PluginAction),
            carry: Some(Carry {
                action: |name| Box::new(RunPluginAction { name }),
                bind: |keys, ctx, name| KeyBinding::new(keys, RunPluginAction { name }, ctx),
            }),
            bare: false,
            repeats: false,
            yields: false,
        },
        command!(
            "stamp_line",
            "keymap-stamp-line",
            Group::Editing,
            LYRICS,
            &["shift-enter"],
            StampLine,
            "keymap-stamp-line.description",
            Reach::Panel
        ),
        command!(
            "stamp_word",
            "keymap-stamp-word",
            Group::Editing,
            LYRICS,
            &["alt-enter"],
            StampWord,
            "keymap-stamp-word.description",
            Reach::Panel
        ),
        command!(
            "canvas_undo",
            "canvas-key-undo",
            Group::Editing,
            UNDO,
            defaults::CANVAS_UNDO,
            Undo,
            "canvas-key-undo.description",
            Reach::Panel
        ),
        command!(
            "canvas_redo",
            "canvas-key-redo",
            Group::Editing,
            UNDO,
            defaults::CANVAS_REDO,
            Redo,
            "canvas-key-redo.description",
            Reach::Panel
        ),
        command!(
            "playlist_cut",
            "keymap-playlist-cut",
            Group::Editing,
            PLAYLISTS,
            defaults::PLAYLIST_CUT,
            CutPlaylistItem,
            "keymap-playlist-cut.description",
            Reach::Panel
        ),
        command!(
            "playlist_paste",
            "keymap-playlist-paste",
            Group::Editing,
            PLAYLISTS,
            defaults::PLAYLIST_PASTE,
            PastePlaylistItem,
            "keymap-playlist-paste.description",
            Reach::Panel
        ),
        command!(
            "canvas_delete",
            "canvas-key-delete",
            Group::Editing,
            CANVAS_ITEM,
            &["delete", "backspace"],
            DeleteItem,
            "canvas-key-delete.description",
            Reach::Panel
        ),
        command!(
            "canvas_group",
            "canvas-key-group",
            Group::Editing,
            CANVAS_ITEM,
            defaults::CANVAS_GROUP,
            GroupItem,
            "canvas-key-group.description",
            Reach::Panel
        ),
        command!(
            "canvas_ungroup",
            "canvas-key-ungroup",
            Group::Editing,
            CANVAS_ITEM,
            defaults::CANVAS_UNGROUP,
            UngroupItem,
            "canvas-key-ungroup.description",
            Reach::Panel
        ),
        command!(
            "canvas_nudge_left",
            "canvas-key-nudge-left",
            Group::Editing,
            CANVAS_ITEM,
            &["left"],
            NudgeLeft,
            "canvas-key-nudge-left.description",
            Reach::Panel
        ),
        command!(
            "canvas_nudge_right",
            "canvas-key-nudge-right",
            Group::Editing,
            CANVAS_ITEM,
            &["right"],
            NudgeRight,
            "canvas-key-nudge-right.description",
            Reach::Panel
        ),
        command!(
            "canvas_nudge_up",
            "canvas-key-nudge-up",
            Group::Editing,
            CANVAS_ITEM,
            &["up"],
            NudgeUp,
            "canvas-key-nudge-up.description",
            Reach::Panel
        ),
        command!(
            "canvas_nudge_down",
            "canvas-key-nudge-down",
            Group::Editing,
            CANVAS_ITEM,
            &["down"],
            NudgeDown,
            "canvas-key-nudge-down.description",
            Reach::Panel
        ),
        command!(
            "canvas_nudge_left_far",
            "canvas-key-nudge-left-far",
            Group::Editing,
            CANVAS_ITEM,
            &["shift-left"],
            NudgeLeftFar,
            "canvas-key-nudge-left-far.description",
            Reach::Panel
        ),
        command!(
            "canvas_nudge_right_far",
            "canvas-key-nudge-right-far",
            Group::Editing,
            CANVAS_ITEM,
            &["shift-right"],
            NudgeRightFar,
            "canvas-key-nudge-right-far.description",
            Reach::Panel
        ),
        command!(
            "canvas_nudge_up_far",
            "canvas-key-nudge-up-far",
            Group::Editing,
            CANVAS_ITEM,
            &["shift-up"],
            NudgeUpFar,
            "canvas-key-nudge-up-far.description",
            Reach::Panel
        ),
        command!(
            "canvas_nudge_down_far",
            "canvas-key-nudge-down-far",
            Group::Editing,
            CANVAS_ITEM,
            &["shift-down"],
            NudgeDownFar,
            "canvas-key-nudge-down-far.description",
            Reach::Panel
        ),
        command!(
            "canvas_step_out",
            "canvas-key-step-out",
            Group::Editing,
            CANVAS_ITEM,
            &["escape"],
            StepOut,
            "canvas-key-step-out.description",
            Reach::Panel
        ),
        command!(
            "canvas_select_all",
            "canvas-key-select-all",
            Group::Editing,
            CANVAS,
            defaults::CANVAS_SELECT_ALL,
            SelectAllItems,
            "canvas-key-select-all.description",
            Reach::Panel
        ),
    ];

    // The other systems have no such thing as a hidden app, so the Keymap page there leaves it out.
    if cfg!(target_os = "macos") {
        commands.push(command!(
            "hide_app",
            "keymap-hide-app",
            Group::Windows,
            None,
            &["cmd-h"],
            HideApp,
            "keymap-hide-app.description"
        ));
        commands.push(command!(
            "hide_others",
            "keymap-hide-others",
            Group::Windows,
            None,
            &["cmd-alt-h"],
            HideOthers,
            "keymap-hide-others.description"
        ));
    }

    commands
});

const SET_SPEED: &str = "set_speed";

pub(crate) const JUMP_TO_PLAYING: &str = "jump_to_playing";

/// Each command whose arguments are known ahead of time, with each argument as a command of its
/// own, so each gets a row to bind a key on.
static PRESETS: LazyLock<Vec<Command>> = LazyLock::new(|| {
    COMMANDS
        .iter()
        .filter_map(|command| Some((command, command.takes?)))
        .flat_map(|(command, takes)| {
            let args: Vec<String> = match takes {
                Takes::Speed => SPEEDS.iter().map(f32::to_string).collect(),
                _ => extra::fixed(takes).into_iter().map(String::from).collect(),
            };

            args.into_iter().map(|arg| Command {
                id: with_arg(command.id, &arg).leak(),
                ..*command
            })
        })
        .collect()
});

/// The id of the preset that runs a command with an argument.
pub fn preset(id: &str, arg: &str) -> Option<&'static str> {
    PRESETS
        .iter()
        .find(|preset| split(preset.id) == (id, Some(arg)))
        .map(|preset| preset.id)
}

/// The id of the preset that plays at a speed.
pub fn speed_preset(speed: f32) -> Option<&'static str> {
    preset(SET_SPEED, &speed.to_string())
}

/// The commands the Keymap page can bind. One that needs an argument is left out, except for
/// the arguments known ahead of time.
pub fn bindable() -> impl Iterator<Item = &'static Command> {
    COMMANDS.iter().flat_map(|command| {
        let itself = command.bare.then_some(command);
        let presets = PRESETS
            .iter()
            .filter(|preset| command.takes.is_some() && split(preset.id).0 == command.id);

        itself.into_iter().chain(presets)
    })
}

pub fn command(id: &str) -> Option<&'static Command> {
    COMMANDS.iter().find(|command| command.id == id)
}

/// gpui's own parse takes any word as a key, so "ctrl-nonsense" binds and never fires.
pub fn parses(chord: &str) -> bool {
    let mut keystrokes = chord.split_whitespace().peekable();
    keystrokes.peek().is_some() && keystrokes.all(|key| Keystroke::parse(key).is_ok())
}

pub fn chords(command: &Command, overrides: &BTreeMap<String, Vec<String>>) -> Vec<String> {
    match overrides.get(command.id) {
        Some(chords) => chords.clone(),

        None => command
            .defaults
            .iter()
            .filter(|chord| !command.yields || !taken(command, chord, overrides))
            .map(|s| s.to_string())
            .collect(),
    }
}

/// Whether a keymap file has `chord` on a command other than `command`, where both would hear it.
fn taken(command: &Command, chord: &str, overrides: &BTreeMap<String, Vec<String>>) -> bool {
    let strokes = |chord: &str| -> Vec<Keystroke> {
        chord
            .split_whitespace()
            .filter_map(|key| Keystroke::parse(key).ok())
            .collect()
    };
    let wanted = strokes(chord);
    let scope = command.scope(chord);

    overrides.iter().any(|(action, held)| {
        let Some(other) = self::command(split(action).0).filter(|other| other.id != command.id)
        else {
            return false;
        };

        held.iter()
            .any(|held| strokes(held) == wanted && overlaps(other.scope(held), scope))
    })
}

pub fn is_default(command: &Command, overrides: &BTreeMap<String, Vec<String>>) -> bool {
    match overrides.get(command.id) {
        Some(chords) => chords.as_slice() == command.defaults,
        None => true,
    }
}

fn overlaps(a: Option<&'static str>, b: Option<&'static str>) -> bool {
    let widen = |scope| if narrowed(scope) { WORKSPACE } else { scope };
    a.is_none() || b.is_none() || widen(a) == widen(b)
}

pub fn clash(
    command: &Command,
    chord: &str,
    overrides: &BTreeMap<String, Vec<String>>,
) -> Option<SharedString> {
    let scope = command.scope(chord);
    COMMANDS
        .iter()
        .chain(PRESETS.iter())
        .filter(|other| other.id != command.id)
        .find(|other| {
            chords(other, overrides)
                .iter()
                .any(|held| held == chord && overlaps(other.scope(held), scope))
        })
        .map(|other| action_label(other.id))
}

struct Layers {
    library: Vec<KeyBinding>,
    strays: Vec<KeyBinding>,
    laid: usize,
}

impl Global for Layers {}

fn fixed() -> Vec<KeyBinding> {
    [
        crate::tags::editor::bindings(),
        crate::tags::rename::bindings(),
        crate::tags::title::bindings(),
        crate::tags::repair::bindings(),
        crate::smart_playlist::bindings(),
        crate::playlist_create::bindings(),
        crate::bookmark_dialog::bindings(),
        crate::bake_dialog::bindings(),
        crate::convert_dialog::bindings(),
        crate::ffmpeg_setup::bindings(),
        crate::lyrics::edit::bindings(),
        crate::shader_editor::bindings(),
        crate::cover::editor::bindings(),
        crate::settings::shader_confirm::bindings(),
        crate::console_window::bindings(),
        rox_panel_api::panel_settings::bindings(),
        rox_panel_api::order::bindings(),
        rox_panels::cover::inspector::bindings(),
        crate::recap_window::bindings(),
        clipboard_keys(),
    ]
    .into_iter()
    .flatten()
    .collect()
}

/// Ctrl+Insert copies and Shift+Insert pastes beside the letter chords, as Windows and the Linux
/// toolkits do. A Mac keyboard has no Insert key.
fn clipboard_keys() -> Vec<KeyBinding> {
    if cfg!(target_os = "macos") {
        return Vec::new();
    }

    use gpui_component::input::{Copy, Paste};

    vec![
        KeyBinding::new("ctrl-insert", Copy, Some("Input")),
        KeyBinding::new("shift-insert", Paste, Some("Input")),
        KeyBinding::new("ctrl-insert", Copy, Some("TextView")),
    ]
}

pub fn init(cx: &mut App) {
    seed(cx);
    apply(cx);
}

fn seed(cx: &mut App) {
    let library: Vec<KeyBinding> = cx.key_bindings().borrow().bindings().cloned().collect();

    let laid = library.len();

    cx.set_global(Layers {
        library,
        strays: Vec::new(),
        laid,
    });
}

static SHORTCUTS: RwLock<BTreeMap<String, String>> = RwLock::new(BTreeMap::new());

pub fn shortcut(id: &str) -> Option<String> {
    SHORTCUTS
        .read()
        .unwrap_or_else(PoisonError::into_inner)
        .get(id)
        .cloned()
}

pub fn apply(cx: &mut App) {
    let overrides = Settings::load().keymap;
    rebuild(&overrides, cx);
}

fn rebuild(overrides: &BTreeMap<String, Vec<String>>, cx: &mut App) {
    adopt_strays(cx);

    let layers = cx.global::<Layers>();
    let mut bindings = layers.library.clone();
    bindings.extend(fixed());

    for command in COMMANDS.iter().filter(|command| command.bare) {
        let chords = chords(command, overrides);
        bindings.extend(chords.iter().filter_map(|chord| command.binding(chord)));
    }
    bindings.extend(carried_bindings(overrides));

    let picker = command(PICK_COLOR).map(|command| chords(command, overrides));
    let held = picker.iter().flatten();
    rox_panel_api::picker::set_held(held.filter_map(|chord| held_modifiers(chord)).collect());

    *SHORTCUTS.write().unwrap_or_else(PoisonError::into_inner) = shown(overrides);

    bindings.extend(layers.strays.iter().cloned());

    cx.global_mut::<Layers>().laid = bindings.len();
    cx.clear_key_bindings();
    cx.bind_keys(bindings);
}

/// The first key of each command that has one, as a menu row shows it. One bound with its
/// argument is there as the keymap file writes it.
fn shown(overrides: &BTreeMap<String, Vec<String>>) -> BTreeMap<String, String> {
    let carried = overrides
        .iter()
        .filter(|(action, _)| split(action).1.is_some() && dispatches(action))
        .filter_map(|(action, chords)| {
            let chord = chords.iter().find(|chord| parses(chord))?;
            Some((action.clone(), display(chord)))
        });

    COMMANDS
        .iter()
        .filter(|command| command.bare)
        .chain(PRESETS.iter())
        .filter_map(|command| {
            let chords = chords(command, overrides);
            Some((command.id.to_string(), display(chords.first()?)))
        })
        .chain(carried)
        .collect()
}

/// Keys bound to a command with its argument, written in the keymap file as
/// `"switch_layout:Cinema": ["ctrl-alt-c"]`.
fn carried_bindings(overrides: &BTreeMap<String, Vec<String>>) -> Vec<KeyBinding> {
    let mut bindings = Vec::new();

    for (action, chords) in overrides {
        let (id, Some(arg)) = split(action) else {
            continue;
        };
        let Some(command) = command(id) else {
            continue;
        };
        let Some(carry) = command.carry else {
            continue;
        };

        for chord in chords.iter().filter(|chord| parses(chord)) {
            let context = bound_context(chord, command.scope(chord));
            bindings.push((carry.bind)(chord, context.as_deref(), arg.to_string()));
        }
    }

    bindings
}

fn adopt_strays(cx: &mut App) {
    let laid = cx.global::<Layers>().laid;
    let strays: Vec<KeyBinding> = cx
        .key_bindings()
        .borrow()
        .bindings()
        .skip(laid)
        .cloned()
        .collect();

    if strays.is_empty() {
        return;
    }

    for stray in &strays {
        log::warn!(
            "keymap: {stray:?} was bound outside keymap.rs after keymap::init; \
             carried through the rebind, but it belongs in keymap::fixed"
        );
    }
    cx.global_mut::<Layers>().strays.extend(strays);
}

pub fn add(id: &str, chord: String, cx: &mut App) {
    edit(id, cx, move |chords| {
        if !chords.contains(&chord) {
            chords.push(chord);
        }
    });
}

pub fn remove(id: &str, chord: &str, cx: &mut App) {
    let chord = chord.to_string();
    edit(id, cx, move |chords| chords.retain(|held| *held != chord));
}

pub fn reset(id: &str, cx: &mut App) {
    let id = id.to_string();
    Settings::update(move |settings| {
        settings.keymap.remove(&id);
    });
    apply(cx);
}

pub fn reset_all(cx: &mut App) {
    Settings::update(|settings| settings.keymap.clear());
    apply(cx);
}

pub fn restore(map: BTreeMap<String, Vec<String>>, cx: &mut App) {
    Settings::update(move |settings| settings.keymap = map);
    apply(cx);
}

fn edit(id: &str, cx: &mut App, change: impl FnOnce(&mut Vec<String>) + Send + 'static) {
    let defaults: Vec<String> = command(id)
        .map(|command| chords(command, &Settings::load().keymap))
        .unwrap_or_default();
    let id = id.to_string();
    Settings::update(move |settings| {
        let chords = settings.keymap.entry(id).or_insert(defaults);
        change(chords);
    });
    apply(cx);
}

pub fn display(chord: &str) -> String {
    if let Some(held) = held_modifiers(chord) {
        return modifier_labels(held).join("+");
    }

    chord
        .split_whitespace()
        .map(|key| match Keystroke::parse(key) {
            Ok(keystroke) => display_keystroke(&keystroke),
            Err(_) => key.to_string(),
        })
        .collect::<Vec<_>>()
        .join(" ")
}

fn modifier_labels(modifiers: Modifiers) -> Vec<&'static str> {
    let mut parts = Vec::new();
    if modifiers.control {
        parts.push(rox_i18n::t_static("keymap-mod-ctrl"));
    }
    if modifiers.alt {
        parts.push(if cfg!(target_os = "macos") {
            rox_i18n::t_static("keymap-mod-option")
        } else {
            rox_i18n::t_static("keymap-mod-alt")
        });
    }
    if modifiers.shift {
        parts.push(rox_i18n::t_static("keymap-mod-shift"));
    }
    if modifiers.platform {
        parts.push(match () {
            _ if cfg!(target_os = "macos") => rox_i18n::t_static("keymap-mod-cmd"),
            _ if cfg!(target_os = "windows") => rox_i18n::t_static("keymap-mod-win"),
            _ => rox_i18n::t_static("keymap-mod-super"),
        });
    }
    if modifiers.function {
        parts.push(rox_i18n::t_static("keymap-mod-fn"));
    }
    parts
}

fn display_keystroke(keystroke: &Keystroke) -> String {
    let mut parts = modifier_labels(keystroke.modifiers);
    let key = key_label(&keystroke.key);
    parts.push(&key);
    parts.join("+")
}

fn key_label(key: &str) -> String {
    match key {
        "escape" => rox_i18n::t!("keymap-key-esc").to_string(),
        "enter" => rox_i18n::t!("hint-key-enter").to_string(),
        "backspace" => rox_i18n::t!("keymap-key-backspace").to_string(),
        "delete" => rox_i18n::t!("keymap-key-delete").to_string(),
        "space" => rox_i18n::t!("keymap-key-space").to_string(),
        "tab" => rox_i18n::t!("keymap-key-tab").to_string(),
        "up" => rox_i18n::t!("keymap-key-up").to_string(),
        "down" => rox_i18n::t!("keymap-key-down").to_string(),
        "left" => rox_i18n::t!("keymap-key-left").to_string(),
        "right" => rox_i18n::t!("keymap-key-right").to_string(),
        "pageup" => rox_i18n::t!("keymap-key-page-up").to_string(),
        "pagedown" => rox_i18n::t!("keymap-key-page-down").to_string(),
        "home" => rox_i18n::t!("keymap-key-home").to_string(),
        "end" => rox_i18n::t!("keymap-key-end").to_string(),
        "insert" => rox_i18n::t!("keymap-key-insert").to_string(),
        key if key.len() == 1 => key.to_uppercase(),
        key => {
            let mut chars = key.chars();
            match chars.next() {
                Some(first) => first.to_uppercase().collect::<String>() + chars.as_str(),
                None => String::new(),
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    use gpui::{KeyContext, TestAppContext, actions};

    actions!(keymap_test, [LibraryKey, StrayKey, InputNewline]);

    fn position(cx: &App, action: &dyn Action) -> Option<usize> {
        cx.key_bindings()
            .borrow()
            .bindings()
            .position(|binding| binding.action().partial_eq(action))
    }

    #[gpui::test]
    fn a_rebind_keeps_every_layer(cx: &mut TestAppContext) {
        cx.update(|cx| {
            cx.bind_keys([KeyBinding::new("ctrl-y", LibraryKey, None)]);
            seed(cx);
            rebuild(&BTreeMap::new(), cx);

            cx.bind_keys([KeyBinding::new("ctrl-u", StrayKey, None)]);
            rebuild(&BTreeMap::new(), cx);
            rebuild(&BTreeMap::new(), cx);

            let library = position(cx, &LibraryKey).expect("the library layer survived");
            let window =
                position(cx, &crate::bake_dialog::Embed).expect("a window's fixed chord survived");
            let command = position(cx, &TogglePlayback).expect("the commands survived");
            let stray = position(cx, &StrayKey).expect("the stray was carried forward");

            assert!(
                library < window,
                "the widget library sits under rox's windows"
            );
            assert!(window < command, "the fixed chords sit under the commands");
            assert!(command < stray, "a stray stays on top, where it was bound");

            let strays = cx
                .key_bindings()
                .borrow()
                .bindings()
                .filter(|binding| binding.action().partial_eq(&StrayKey))
                .count();
            assert_eq!(strays, 1, "a second rebuild adopted the stray again");
        });
    }

    /// Multi-line inputs bind the save chord to a newline, so the editor's action has to win.
    #[gpui::test]
    fn a_multi_line_editor_takes_its_chord_from_its_input(cx: &mut TestAppContext) {
        cx.update(|cx| {
            cx.bind_keys([KeyBinding::new(
                "secondary-enter",
                InputNewline,
                Some("Input"),
            )]);
            seed(cx);
            rebuild(&BTreeMap::new(), cx);

            let chord = Keystroke::parse("secondary-enter").unwrap();
            let editors: [(&str, &dyn Action); 2] = [
                ("SearchInput LyricsEdit", &crate::lyrics::edit::Save),
                ("ShaderEditor", &crate::shader_editor::Apply),
            ];
            for (window, wants) in editors {
                let stack = [
                    KeyContext::parse(window).unwrap(),
                    KeyContext::parse("Input").unwrap(),
                ];
                let (bindings, _) = cx
                    .key_bindings()
                    .borrow()
                    .bindings_for_input(std::slice::from_ref(&chord), &stack);

                let first = bindings.first().expect("the chord is bound");
                assert!(
                    first.action().partial_eq(wants),
                    "{window}: the input's newline won the chord"
                );
            }
        });
    }

    actions!(keymap_test, [InputUndo]);

    /// The panel restore shares the undo chord, so every place that keeps its own undo must win it.
    #[gpui::test]
    fn the_undo_chord_reaches_each_undo_by_focus(cx: &mut TestAppContext) {
        cx.update(|cx| {
            let chord = defaults::CANVAS_UNDO[0];
            cx.bind_keys([KeyBinding::new(chord, InputUndo, Some("Input"))]);
            seed(cx);
            rebuild(&BTreeMap::new(), cx);

            let stroke = Keystroke::parse(chord).unwrap();
            let cases: [(&str, &dyn Action); 6] = [
                ("Workspace Input", &InputUndo),
                ("Workspace Canvas", &Undo),
                ("Workspace QueueUndo", &Undo),
                ("Workspace PlaylistsUndo", &Undo),
                ("Workspace", &ReopenClosedPanel),
                ("Root LayoutTree", &ReopenClosedPanel),
            ];
            for (path, wants) in cases {
                let stack: Vec<KeyContext> = path
                    .split(' ')
                    .map(|context| KeyContext::parse(context).unwrap())
                    .collect();
                let (bindings, _) = cx
                    .key_bindings()
                    .borrow()
                    .bindings_for_input(std::slice::from_ref(&stroke), &stack);

                let first = bindings.first().expect("the chord is bound");
                assert!(
                    first.action().partial_eq(wants),
                    "{path}: the wrong undo won"
                );
            }

            let stack = [KeyContext::parse("Root").unwrap()];
            let (bindings, _) = cx
                .key_bindings()
                .borrow()
                .bindings_for_input(std::slice::from_ref(&stroke), &stack);
            assert!(
                bindings.is_empty(),
                "a plain window, like the tag editor, gets no panel restore"
            );
        });
    }

    #[cfg(not(target_os = "macos"))]
    #[gpui::test]
    fn insert_chords_copy_and_paste_where_the_letter_chords_do(cx: &mut TestAppContext) {
        use gpui_component::input::{Copy, Paste};

        cx.update(|cx| {
            seed(cx);
            rebuild(&BTreeMap::new(), cx);

            let cases: [(&str, &str, &dyn Action); 5] = [
                ("Workspace Input", "ctrl-insert", &Copy),
                ("Workspace Input", "shift-insert", &Paste),
                ("Workspace SearchInput Input", "shift-insert", &Paste),
                ("Workspace TextView", "ctrl-insert", &Copy),
                ("Console", "ctrl-insert", &crate::console_window::Copy),
            ];
            for (path, chord, wants) in cases {
                let stroke = Keystroke::parse(chord).unwrap();
                let stack: Vec<KeyContext> = path
                    .split(' ')
                    .map(|context| KeyContext::parse(context).unwrap())
                    .collect();
                let (bindings, _) = cx
                    .key_bindings()
                    .borrow()
                    .bindings_for_input(std::slice::from_ref(&stroke), &stack);

                let first = bindings.first().expect("the chord is bound");
                assert!(
                    first.action().partial_eq(wants),
                    "{path}: {chord} reached the wrong action"
                );
            }

            let stroke = Keystroke::parse("shift-insert").unwrap();
            let stack = [KeyContext::parse("Workspace").unwrap()];
            let (bindings, _) = cx
                .key_bindings()
                .borrow()
                .bindings_for_input(std::slice::from_ref(&stroke), &stack);
            assert!(bindings.is_empty(), "outside a field the chord stays free");
        });
    }

    /// A dropdown's search box is a bare `Input` under the workspace, with no `SearchInput`
    /// around it, so the typing guard has to hold on `Input` alone.
    #[gpui::test]
    fn every_typed_key_reaches_a_text_field_and_works_outside_one(cx: &mut TestAppContext) {
        cx.update(|cx| {
            seed(cx);
            rebuild(&BTreeMap::new(), cx);

            let commands: Vec<&str> = COMMANDS.iter().map(|c| c.action_name).collect();
            let stack = |path: &str| -> Vec<KeyContext> {
                path.split(' ')
                    .map(|context| KeyContext::parse(context).unwrap())
                    .collect()
            };

            let mut typed: Vec<String> = ('a'..='z')
                .chain('0'..='9')
                .map(String::from)
                .chain(["space", ",", ".", "/", "-", "=", "[", "]"].map(String::from))
                .chain(('a'..='z').map(|c| format!("shift-{c}")))
                .collect();
            for command in COMMANDS.iter() {
                let chords = command.defaults.iter().filter(|c| types(c));
                typed.extend(chords.map(|c| c.to_string()));
            }

            let fields = [
                "Workspace Input",
                "Workspace Canvas CanvasSelected Select List Input",
                "Workspace LyricsEdit Input",
            ];
            for field in fields {
                for chord in &typed {
                    let stroke = Keystroke::parse(chord).unwrap();
                    let (bindings, _) = cx
                        .key_bindings()
                        .borrow()
                        .bindings_for_input(std::slice::from_ref(&stroke), &stack(field));

                    let taken = bindings
                        .iter()
                        .find(|binding| commands.contains(&binding.action().name()));
                    assert!(
                        taken.is_none(),
                        "{field}: {chord} runs {}",
                        taken.unwrap().action().name()
                    );
                }
            }

            let outside: [(&str, &dyn Action); 3] =
                [("m", &AddBookmark), ("n", &Cue), ("l", &AbRepeat)];
            for (chord, wants) in outside {
                let stroke = Keystroke::parse(chord).unwrap();
                let (bindings, _) = cx
                    .key_bindings()
                    .borrow()
                    .bindings_for_input(std::slice::from_ref(&stroke), &stack("Workspace"));
                let first = bindings.first().expect("the key is bound outside a field");
                assert!(first.action().partial_eq(wants), "{chord} outside a field");
            }
        });
    }

    const PANEL_SCOPED: &[&str] = &[
        "type_ahead_next",
        "type_ahead_prev",
        "next_tab",
        "prev_tab",
        "close_panel",
        "open_panel_settings",
        "pick_color",
        "toggle_zoom",
        "stamp_line",
        "stamp_word",
        "canvas_undo",
        "canvas_redo",
        "playlist_cut",
        "playlist_paste",
        "canvas_delete",
        "canvas_group",
        "canvas_ungroup",
        "canvas_nudge_left",
        "canvas_nudge_right",
        "canvas_nudge_up",
        "canvas_nudge_down",
        "canvas_nudge_left_far",
        "canvas_nudge_right_far",
        "canvas_nudge_up_far",
        "canvas_nudge_down_far",
        "canvas_step_out",
        "canvas_select_all",
    ];

    #[test]
    fn labels_follow_the_language() {
        let rescan = command("rescan_library").expect("the keymap has it");

        rox_i18n::pin_thread_locale(rox_i18n::SOURCE_LOCALE);
        assert_eq!(rescan.label().as_ref(), "Rescan Library");

        rox_i18n::pin_thread_locale("de");
        assert_eq!(rescan.label().as_ref(), "Bibliothek neu einlesen");
    }

    #[test]
    fn every_command_has_its_strings() {
        rox_i18n::pin_thread_locale(rox_i18n::SOURCE_LOCALE);

        for command in COMMANDS.iter() {
            assert!(
                !command.label().starts_with('⟦'),
                "{} has no label",
                command.id
            );
            assert!(
                !command.description().starts_with('⟦'),
                "{} has no description",
                command.id
            );
        }
    }

    #[test]
    fn every_command_declares_a_reach() {
        for command in COMMANDS.iter() {
            let expected = if PANEL_SCOPED.contains(&command.id) {
                Reach::Panel
            } else {
                Reach::Global
            };

            assert!(
                command.reach == expected,
                "{} declares the wrong reach",
                command.id
            );
        }
    }

    #[test]
    fn no_command_id_holds_the_argument_separator() {
        for command in COMMANDS.iter() {
            assert!(!command.id.contains(ARG), "{} would split", command.id);
            assert_eq!(split(command.id), (command.id, None));
        }
    }

    #[test]
    fn a_stored_command_runs_as_it_did_before_arguments() {
        for command in global_commands().filter(|command| command.takes.is_none()) {
            assert!(dispatches(command.id), "{} stopped dispatching", command.id);
            assert!(
                !dispatches(&with_arg(command.id, "x")),
                "{} took an argument it has no use for",
                command.id
            );
        }
    }

    #[test]
    fn a_layout_switch_runs_only_with_its_layout() {
        assert!(dispatches("switch_layout:Cinema"));
        assert!(!dispatches("switch_layout"));
        assert!(!dispatches("switch_layout:"));

        assert_eq!(split("switch_layout:A:B"), ("switch_layout", Some("A:B")));
        assert_eq!(with_arg("switch_layout", "Cinema"), "switch_layout:Cinema");
    }

    #[test]
    fn a_plugin_action_runs_only_with_its_name_and_says_when_its_gone() {
        rox_i18n::pin_thread_locale(rox_i18n::SOURCE_LOCALE);

        assert!(dispatches("run_plugin_action:tones/export"));
        assert!(!dispatches("run_plugin_action"));
        assert_eq!(
            command("run_plugin_action").and_then(|c| c.takes),
            Some(Takes::PluginAction)
        );

        let label = action_label("run_plugin_action:gone/export");
        assert!(label.contains("gone/export"), "{label}");
    }

    #[test]
    fn a_layout_switch_is_labelled_by_its_layout() {
        rox_i18n::pin_thread_locale(rox_i18n::SOURCE_LOCALE);

        assert_eq!(
            action_label("switch_layout:Cinema").as_ref(),
            "Switch to Cinema"
        );
        assert_eq!(
            action_label("toggle_playback"),
            command("toggle_playback").unwrap().label()
        );
    }

    #[gpui::test]
    fn the_listening_commands_bind_and_a_saved_stats_key_still_opens_stats(
        cx: &mut TestAppContext,
    ) {
        let mut overrides = BTreeMap::new();
        overrides.insert("open_stats".to_string(), vec!["ctrl-alt-s".to_string()]);
        overrides.insert("open_recap".to_string(), vec!["ctrl-alt-y".to_string()]);
        overrides.insert("export_listens".to_string(), vec!["ctrl-alt-e".to_string()]);

        for id in ["open_stats", "open_recap", "export_listens"] {
            assert!(dispatches(id), "{id} doesn't dispatch");
        }
        assert_eq!(
            command("open_recap").map(|command| command.action_name),
            Some(OpenRecap.name())
        );

        cx.update(|cx| {
            seed(cx);
            rebuild(&overrides, cx);

            let bound = |chord: &str| {
                let typed = [Keystroke::parse(chord).unwrap()];
                cx.key_bindings()
                    .borrow()
                    .bindings()
                    .filter(|binding| binding.match_keystrokes(&typed) == Some(false))
                    .map(|binding| binding.action().boxed_clone())
                    .collect::<Vec<_>>()
            };

            assert!(bound("ctrl-alt-s").iter().any(|a| a.partial_eq(&OpenStats)));
            assert!(bound("ctrl-alt-y").iter().any(|a| a.partial_eq(&OpenRecap)));
            assert!(
                bound("ctrl-alt-e")
                    .iter()
                    .any(|a| a.partial_eq(&ExportListens))
            );
        });
    }

    #[test]
    fn a_key_binds_a_layout_switch_by_name() {
        let mut overrides = BTreeMap::new();
        overrides.insert(
            "switch_layout:Cinema".to_string(),
            vec!["ctrl-alt-c".to_string()],
        );
        overrides.insert("switch_layout".to_string(), vec!["ctrl-alt-d".to_string()]);
        overrides.insert(
            "toggle_playback:x".to_string(),
            vec!["ctrl-alt-e".to_string()],
        );

        let bound = carried_bindings(&overrides);
        assert_eq!(bound.len(), 1);
        assert!(bound[0].action().partial_eq(&SwitchLayout {
            name: "Cinema".to_string()
        }));
    }

    #[test]
    fn a_view_switch_runs_only_with_its_view() {
        assert!(dispatches("show_view:Lyrics"));
        assert!(!dispatches("show_view"));
        assert!(!dispatches("show_view:"));

        assert_eq!(
            split("show_view:Now: Live"),
            ("show_view", Some("Now: Live"))
        );
        assert_eq!(with_arg("show_view", "Lyrics"), "show_view:Lyrics");
        assert_eq!(
            command("show_view").and_then(|c| c.takes),
            Some(Takes::View)
        );

        for id in [
            "view_back",
            "view_forward",
            "next_view",
            "prev_view",
            "toggle_navigation_fold",
        ] {
            assert!(dispatches(id), "{id} runs bare");
            assert!(!dispatches(&with_arg(id, "Lyrics")), "{id} takes nothing");
        }
    }

    #[test]
    fn a_jump_runs_with_a_view_and_without_one() {
        rox_i18n::pin_thread_locale(rox_i18n::SOURCE_LOCALE);

        assert!(dispatches("jump_to_playing"));
        assert!(dispatches("jump_to_playing:Songs"));
        assert!(bindable().any(|command| command.id == JUMP_TO_PLAYING));
        assert_eq!(action_label("jump_to_playing").as_ref(), "Jump to Playing");
        assert_eq!(
            action_label("jump_to_playing:Songs").as_ref(),
            "Jump to Playing in Songs"
        );
    }

    #[gpui::test]
    fn a_saved_jump_key_stays_and_one_with_a_view_binds_beside_it(cx: &mut TestAppContext) {
        let mut overrides = BTreeMap::new();
        overrides.insert(
            "jump_to_playing".to_string(),
            vec!["ctrl-alt-j".to_string()],
        );
        overrides.insert(
            "jump_to_playing:Songs".to_string(),
            vec!["ctrl-alt-k".to_string()],
        );

        cx.update(|cx| {
            seed(cx);
            rebuild(&overrides, cx);

            let bound = |chord: &str| {
                let typed = [Keystroke::parse(chord).unwrap()];
                cx.key_bindings()
                    .borrow()
                    .bindings()
                    .filter(|binding| binding.match_keystrokes(&typed) == Some(false))
                    .map(|binding| binding.action().boxed_clone())
                    .collect::<Vec<_>>()
            };

            let bare = bound("ctrl-alt-j");
            assert!(bare.len() == 1 && bare[0].partial_eq(&JumpToPlaying));

            let named = bound("ctrl-alt-k");
            assert!(
                named.len() == 1
                    && named[0].partial_eq(&JumpToPlayingIn {
                        view: "Songs".to_string()
                    })
            );
        });
    }

    #[test]
    fn a_view_switch_is_labelled_by_its_view() {
        rox_i18n::pin_thread_locale(rox_i18n::SOURCE_LOCALE);

        assert_eq!(action_label("show_view:Lyrics").as_ref(), "Show Lyrics");
        assert_eq!(
            action_label("show_view"),
            command("show_view").unwrap().label()
        );
    }

    #[test]
    fn a_key_binds_a_view_switch_by_name() {
        let mut overrides = BTreeMap::new();
        overrides.insert(
            "show_view:Lyrics".to_string(),
            vec!["ctrl-alt-y".to_string()],
        );
        overrides.insert("show_view".to_string(), vec!["ctrl-alt-u".to_string()]);

        let bound = carried_bindings(&overrides);
        assert_eq!(bound.len(), 1);
        assert!(bound[0].action().partial_eq(&ShowView {
            name: "Lyrics".to_string()
        }));
    }

    #[test]
    fn each_preset_speed_runs_and_names_its_own_speed() {
        rox_i18n::pin_thread_locale(rox_i18n::SOURCE_LOCALE);

        let presets: Vec<&Command> = bindable()
            .filter(|command| command.takes == Some(Takes::Speed))
            .collect();
        assert_eq!(presets.len(), SPEEDS.len());

        for (preset, speed) in presets.iter().zip(SPEEDS) {
            assert!(dispatches(preset.id), "{} doesn't run", preset.id);

            let arg = split(preset.id).1.expect("a preset carries its speed");
            assert_eq!(speed_arg(arg), Some(speed));
            assert_eq!(
                action_label(preset.id).as_ref(),
                format!("Play at {}", speed_label(speed))
            );
        }

        assert!(!dispatches(SET_SPEED), "no speed runs nothing");
        assert_eq!(
            action_label("set_speed:fast").as_ref(),
            "Play at fast",
            "a speed that reads as none is shown as written"
        );
    }

    #[test]
    fn a_key_binds_a_preset_speed_and_shows_a_clash_both_ways() {
        let mut overrides = BTreeMap::new();
        overrides.insert("set_speed:1.5".to_string(), vec!["ctrl-alt-c".to_string()]);
        overrides.insert("speed_up".to_string(), vec!["ctrl-alt-c".to_string()]);

        let bound = carried_bindings(&overrides);
        assert_eq!(bound.len(), 1);
        assert!(bound[0].action().partial_eq(&SetSpeed {
            speed: "1.5".to_string()
        }));

        let preset = bindable()
            .find(|command| command.id == "set_speed:1.5")
            .expect("1.5x is a preset");
        let step = command("speed_up").unwrap();
        assert_eq!(chords(preset, &overrides), ["ctrl-alt-c"]);
        assert!(!is_default(preset, &overrides));
        assert_eq!(clash(preset, "ctrl-alt-c", &overrides), Some(step.label()));
        assert_eq!(
            clash(step, "ctrl-alt-c", &overrides),
            Some(action_label(preset.id))
        );
    }

    #[test]
    fn only_the_small_steps_repeat_while_held() {
        let steps = [
            "pitch_down",
            "pitch_up",
            "seek_backward",
            "seek_forward",
            "speed_down",
            "speed_up",
            "step_backward",
            "step_forward",
            "volume_down",
            "volume_up",
        ];
        for command in COMMANDS.iter() {
            assert_eq!(
                command.repeats,
                steps.contains(&command.id),
                "{}",
                command.id
            );
        }

        assert!(repeats("speed_up"));
        assert!(!repeats("speed_up:x"), "an action that can't run");
        assert!(!repeats("set_speed:1.5"));
        assert!(!repeats(""));
    }

    #[test]
    fn a_command_with_known_arguments_has_a_row_for_each() {
        rox_i18n::pin_thread_locale(rox_i18n::SOURCE_LOCALE);

        let rows: Vec<&str> = bindable().map(|command| command.id).collect();
        for id in [
            "set_volume:50",
            "sleep_timer:30",
            "shuffle_by:albums",
            "rate_playing:0",
            "open_settings_page:audio",
            "set_theme:system",
            "nightcore",
            "undo_queue",
        ] {
            assert!(rows.contains(&id), "{id} has no row");
            assert!(dispatches(id), "{id} runs nothing");
        }

        // These depend on what's saved, connected or in the library.
        for id in ["set_volume", "play_playlist", "play_genre", "output_device"] {
            assert!(!rows.contains(&id), "{id} has a row");
            assert!(!dispatches(id), "{id} runs with nothing picked");
        }

        assert_eq!(action_label("set_volume:50").as_ref(), "Set Volume: 50%");
        assert_eq!(
            action_label("play_genre:Drum: Bass").as_ref(),
            "Play Genre: Drum: Bass"
        );
        assert_eq!(preset("sleep_timer", "30"), Some("sleep_timer:30"));
        assert_eq!(preset("sleep_timer", "31"), None);
    }

    #[test]
    fn a_key_binds_a_playlist_by_id() {
        let mut overrides = BTreeMap::new();
        overrides.insert("play_playlist:7".to_string(), vec!["ctrl-alt-c".into()]);

        let bound = carried_bindings(&overrides);
        assert_eq!(bound.len(), 1);
        assert!(
            bound[0]
                .action()
                .partial_eq(&PlayPlaylist { arg: "7".into() })
        );
    }

    #[test]
    fn a_preset_speed_shows_its_key() {
        for speed in SPEEDS {
            assert!(speed_preset(speed).is_some(), "{speed} has no preset");
        }
        assert_eq!(speed_preset(0.75), Some("set_speed:0.75"));
        assert_eq!(speed_preset(1.1), None);

        let mut overrides = BTreeMap::new();
        overrides.insert("set_speed:0.75".to_string(), vec!["ctrl-alt-c".to_string()]);

        // Read from the table itself: every test that rebinds overwrites the shared copy.
        let shown = shown(&overrides);
        assert_eq!(shown.get("set_speed:0.75"), Some(&display("ctrl-alt-c")));
    }

    #[test]
    fn the_speed_commands_ship_without_keys() {
        for id in ["speed_up", "speed_down", SET_SPEED] {
            let command = command(id).expect("a speed command");
            assert!(command.defaults.is_empty(), "{id} ships with a key");
        }

        assert!(dispatches("speed_up") && dispatches("speed_down"));
    }

    #[test]
    fn only_the_view_steps_ship_with_keys() {
        let keyed = |id: &str| !command(id).expect("a view command").defaults.is_empty();

        assert!(keyed("view_back") && keyed("view_forward"));
        for id in [
            "show_view",
            "next_view",
            "prev_view",
            "toggle_navigation_fold",
        ] {
            assert!(!keyed(id), "{id} ships with a key");
        }
    }

    /// A keymap file that binds a view step's chord to another command keeps that binding, and
    /// the Keymap page shows the two as a clash.
    #[gpui::test]
    fn the_view_steps_take_their_chords_and_a_saved_keymap_keeps_its_own(cx: &mut TestAppContext) {
        cx.update(|cx| {
            seed(cx);
            rebuild(&BTreeMap::new(), cx);

            let back = defaults::VIEW_BACK[0];
            let workspace = [KeyContext::parse("Workspace").unwrap()];
            let first = |cx: &App, chord: &str| {
                let stroke = Keystroke::parse(chord).unwrap();
                cx.key_bindings()
                    .borrow()
                    .bindings_for_input(std::slice::from_ref(&stroke), &workspace)
                    .0
                    .first()
                    .map(|binding| binding.action().boxed_clone())
            };
            assert!(
                first(cx, back).is_some_and(|action| action.partial_eq(&ViewBack)),
                "{back} steps back"
            );

            let mut saved = BTreeMap::new();
            saved.insert("seek_backward".to_string(), vec![back.to_string()]);
            rebuild(&saved, cx);
            let bound: Vec<Box<dyn Action>> = {
                let stroke = Keystroke::parse(back).unwrap();
                cx.key_bindings()
                    .borrow()
                    .bindings_for_input(std::slice::from_ref(&stroke), &workspace)
                    .0
                    .iter()
                    .map(|binding| binding.action().boxed_clone())
                    .collect()
            };
            assert!(bound.iter().any(|action| action.partial_eq(&SeekBackward)));
            assert!(bound.iter().any(|action| action.partial_eq(&ViewBack)));

            let seek = command("seek_backward").unwrap();
            assert_eq!(
                clash(seek, back, &saved),
                Some(command("view_back").unwrap().label()),
                "the Keymap page names the clash"
            );
        });
    }

    /// The palette's key was the search's second one. A keymap file that has it on any command
    /// keeps it there, and the palette goes without until someone gives it a key.
    #[test]
    fn a_key_someone_uses_is_not_taken_by_the_palette() {
        let palette = command("open_command_palette").unwrap();
        let search = command("open_quick_play").unwrap();
        let key = defaults::COMMAND_PALETTE[0];
        let find = defaults::QUICK_PLAY[0];

        let saved = |id: &str, keys: &[&str]| {
            BTreeMap::from([(id.to_string(), keys.iter().map(|k| k.to_string()).collect())])
        };

        let untouched = BTreeMap::new();
        assert_eq!(chords(palette, &untouched), [key]);
        assert_eq!(chords(search, &untouched), [find]);

        let kept = [
            saved("open_quick_play", &[find, key, "f3"]),
            saved("seek_backward", &[key]),
            saved("switch_layout:Cinema", &[key]),
        ];
        for overrides in &kept {
            assert!(chords(palette, overrides).is_empty(), "{overrides:?}");
        }
        assert_eq!(chords(search, &kept[0]), [find, key, "f3"]);

        for overrides in [
            saved("open_quick_play", &["f3"]),
            saved("open_quick_play", &[]),
            saved("gone_command", &[key]),
        ] {
            assert_eq!(chords(palette, &overrides), [key], "{overrides:?}");
        }

        let mut asked = saved("open_quick_play", &[find, key]);
        asked.insert(palette.id.to_string(), vec![key.to_string()]);
        assert_eq!(chords(palette, &asked), [key], "a key set by hand stays");
    }

    #[gpui::test]
    fn a_kept_search_key_still_opens_the_search(cx: &mut TestAppContext) {
        cx.update(|cx| {
            seed(cx);
            let key = defaults::COMMAND_PALETTE[0];
            let workspace = [KeyContext::parse("Workspace").unwrap()];
            let bound = |cx: &App| -> Vec<Box<dyn Action>> {
                let stroke = Keystroke::parse(key).unwrap();
                cx.key_bindings()
                    .borrow()
                    .bindings_for_input(std::slice::from_ref(&stroke), &workspace)
                    .0
                    .iter()
                    .map(|binding| binding.action().boxed_clone())
                    .collect()
            };

            rebuild(&BTreeMap::new(), cx);
            assert!(bound(cx).iter().all(|a| a.partial_eq(&OpenCommandPalette)));
            assert!(!bound(cx).is_empty());

            let saved = BTreeMap::from([(
                "open_quick_play".to_string(),
                vec![defaults::QUICK_PLAY[0].to_string(), key.to_string()],
            )]);
            rebuild(&saved, cx);
            assert!(bound(cx).iter().all(|a| a.partial_eq(&OpenQuickPlay)));
            assert!(!bound(cx).is_empty());
        });
    }

    #[test]
    fn a_layout_switch_shows_its_own_key() {
        let overrides = BTreeMap::from([(
            "switch_layout:Cinema".to_string(),
            vec!["ctrl-alt-c".to_string()],
        )]);

        let shown = shown(&overrides);
        assert_eq!(
            shown.get("switch_layout:Cinema"),
            Some(&display("ctrl-alt-c"))
        );
        assert!(!shown.contains_key("switch_layout"));
    }

    /// A new global command would show its group's glyph and look like every other one in it.
    #[test]
    fn every_command_the_palette_lists_has_a_glyph_of_its_own() {
        // These are what their group's glyph shows.
        const PLAIN: &[&str] = &[
            "browse_workspaces",
            "show_view",
            "toggle_menubar",
            "toggle_playback",
        ];

        let plain: Vec<&str> = global_commands()
            .filter(|command| command.icon() == command.group.icon())
            .map(|command| command.id)
            .filter(|id| !PLAIN.contains(id))
            .collect();

        assert!(plain.is_empty(), "{plain:?}");
    }

    #[test]
    fn dispatch_refuses_an_unknown_id() {
        assert!(
            !COMMANDS
                .iter()
                .any(|command| command.id == "no_such_command"),
            "the fixture id has become a real command"
        );
    }

    #[test]
    fn global_commands_excludes_the_panel_tier() {
        assert_eq!(
            global_commands().count(),
            COMMANDS.len() - PANEL_SCOPED.len()
        );
    }

    #[test]
    fn ids_are_unique() {
        let mut ids: Vec<&str> = COMMANDS.iter().map(|command| command.id).collect();
        ids.sort_unstable();
        let count = ids.len();
        ids.dedup();
        assert_eq!(ids.len(), count, "two commands share a settings id");
    }

    #[test]
    fn defaults_parse() {
        for command in COMMANDS.iter() {
            for chord in command.defaults {
                assert!(parses(chord), "{} ships an unbindable {chord}", command.id);
            }
        }
    }

    #[test]
    fn defaults_do_not_clash() {
        let overrides = BTreeMap::new();
        for command in COMMANDS.iter() {
            for chord in command.defaults {
                assert_eq!(
                    clash(command, chord, &overrides),
                    None,
                    "{} shares {chord} with another command",
                    command.id
                );
            }
        }
    }

    #[test]
    fn a_chord_of_modifiers_alone_is_held() {
        let held = held_modifiers("ctrl-alt-shift").unwrap();
        assert!(held.control && held.alt && held.shift && !held.platform);
        assert_eq!(held_chord(held).as_deref(), Some("ctrl-alt-shift"));

        for chord in [
            "ctrl-shift-a",
            "shift",
            "ctrl",
            "",
            "ctrl--",
            "ctrl-shift-,",
        ] {
            assert_eq!(held_modifiers(chord), None, "{chord:?}");
        }
        assert_eq!(held_chord(Modifiers::shift()), None);

        // Reset is offered by comparing with these, so they're written as a recording is.
        for chord in defaults::PICK_COLOR {
            let held = held_modifiers(chord).unwrap();
            assert_eq!(held_chord(held).as_deref(), Some(*chord));
        }
    }

    /// Ctrl and Alt together is what Windows says for AltGr on layouts that have it.
    #[test]
    fn the_color_picker_takes_more_than_alt_gr() {
        for chord in defaults::PICK_COLOR {
            assert_eq!(held_modifiers(chord).unwrap().number_of_modifiers(), 3);
        }
    }

    #[test]
    fn display_reads_as_keycaps() {
        assert_eq!(
            display("ctrl-shift"),
            format!(
                "{}+{}",
                rox_i18n::t_static("keymap-mod-ctrl"),
                rox_i18n::t_static("keymap-mod-shift")
            )
        );
        assert_eq!(
            display("ctrl-shift-s"),
            format!(
                "{}+{}+S",
                rox_i18n::t_static("keymap-mod-ctrl"),
                rox_i18n::t_static("keymap-mod-shift")
            )
        );
        assert_eq!(
            display("space"),
            rox_i18n::t!("keymap-key-space").to_string()
        );
        assert_eq!(
            display("shift-escape"),
            format!(
                "{}+{}",
                rox_i18n::t_static("keymap-mod-shift"),
                rox_i18n::t!("keymap-key-esc")
            )
        );
    }

    #[test]
    fn empty_chords_do_not_parse() {
        assert!(!parses(""));
        assert!(!parses("   "));
    }

    #[test]
    fn loose_chords_still_bind() {
        assert!(parses("ctrl"));
        assert!(parses("ctrl-nonsense"));
        assert!(parses("ctrl-k ctrl-s"), "a two-keystroke sequence");
    }

    #[test]
    fn shift_alone_is_typing() {
        assert!(!modified("space"));
        assert!(!modified("left"));
        assert!(!modified("shift-left"));
        assert!(modified("ctrl-f"));
        assert!(modified("alt-left"));
        assert!(modified("cmd-space"));
    }

    #[test]
    fn sequences_read_their_opening_chord() {
        assert!(modified("ctrl-k left"));
        assert!(!modified("g ctrl-f"));
    }

    #[test]
    fn modified_playback_chords_reach_the_search_box() {
        let seek = COMMANDS
            .iter()
            .find(|c| c.id == "seek_forward")
            .expect("seek_forward is bound");
        assert_eq!(seek.context, SEEK, "the fixture moved scope");
        assert_eq!(seek.scope("right"), SEEK);
        assert_eq!(seek.scope("ctrl-f"), WORKSPACE);
    }

    #[test]
    fn widened_chords_clash_with_the_workspace() {
        let seek = COMMANDS
            .iter()
            .find(|c| c.id == "seek_forward")
            .expect("seek_forward is bound");
        let focus = COMMANDS
            .iter()
            .find(|c| c.id == "focus_search")
            .expect("focus_search is bound");
        let overrides = BTreeMap::new();
        assert_eq!(
            clash(seek, focus.defaults[0], &overrides),
            Some(focus.label()),
            "a modified playback chord binds where Focus Search lives"
        );
        assert_eq!(
            clash(seek, "right", &overrides),
            None,
            "a bare one still bows out of the search box"
        );
    }

    #[test]
    fn other_scopes_do_not_widen() {
        for command in COMMANDS.iter().filter(|c| !narrowed(c.context)) {
            assert_eq!(
                command.scope("ctrl-f"),
                command.context,
                "{} widened out of its own scope",
                command.id
            );
        }
    }
}
