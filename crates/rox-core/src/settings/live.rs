use std::path::PathBuf;
use std::sync::RwLock;
use std::sync::atomic::{AtomicBool, AtomicU8, Ordering};

use gpui::{App, SharedString, WindowAppearance, WindowDecorations};
use serde::{Deserialize, Serialize};

use rox_design::palette;

use super::GainModeSetting;

#[derive(Clone, Copy, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Theme {
    Dark,
    Light,
    #[default]
    System,
}

static THEME: RwLock<Theme> = RwLock::new(Theme::Dark);

/// Cached: the platform read borrows the whole Wayland client, which panics inside window
/// construction.
static OS_APPEARANCE: RwLock<WindowAppearance> = RwLock::new(WindowAppearance::Light);

pub fn theme() -> Theme {
    *THEME.read().unwrap()
}

pub fn set_theme(theme: Theme, cx: &mut App) {
    *THEME.write().unwrap() = theme;
    palette::set_mode(resolve_theme(theme), theme_switch_ease(), cx);
}

fn theme_switch_ease() -> std::time::Duration {
    if reduce_motion() {
        std::time::Duration::ZERO
    } else {
        palette::theme_ease()
    }
}

pub fn set_language(language: Option<&str>, cx: &mut App) {
    rox_i18n::set_locale(language);
    cx.default_global::<LanguageSwitch>().0 += 1;
    cx.refresh_windows();
}

#[derive(Default)]
pub struct LanguageSwitch(pub u64);

impl gpui::Global for LanguageSwitch {}

/// The macOS menu bar is a snapshot AppKit never re-reads.
#[derive(Default)]
pub struct MenuStates(pub u64);

impl gpui::Global for MenuStates {}

fn menu_states_moved(cx: &mut App) {
    cx.default_global::<MenuStates>().0 += 1;
}

fn resolve_theme(theme: Theme) -> palette::Mode {
    match theme {
        Theme::Dark => palette::Mode::Dark,
        Theme::Light => palette::Mode::Light,
        Theme::System => match *OS_APPEARANCE.read().unwrap() {
            WindowAppearance::Dark | WindowAppearance::VibrantDark => palette::Mode::Dark,
            WindowAppearance::Light | WindowAppearance::VibrantLight => palette::Mode::Light,
        },
    }
}

/// The only place the platform read is safe, since the event loop isn't running yet.
pub fn seed_os_appearance(cx: &App) {
    *OS_APPEARANCE.write().unwrap() = cx.window_appearance();
}

pub fn note_os_appearance(appearance: WindowAppearance, cx: &mut App) {
    *OS_APPEARANCE.write().unwrap() = appearance;
    if theme() == Theme::System {
        palette::set_mode(resolve_theme(Theme::System), theme_switch_ease(), cx);
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum ReduceMotion {
    #[default]
    System,
    On,
    Off,
}

pub const SYSTEM_REPORTS_MOTION: bool = cfg!(any(target_os = "linux", target_os = "windows"));

static REDUCE_MOTION: RwLock<ReduceMotion> = RwLock::new(ReduceMotion::System);

static SYSTEM_REDUCES_MOTION: AtomicBool = AtomicBool::new(false);

pub fn reduce_motion_choice() -> ReduceMotion {
    *REDUCE_MOTION.read().unwrap()
}

pub fn reduce_motion() -> bool {
    resolve_reduce_motion(
        reduce_motion_choice(),
        SYSTEM_REDUCES_MOTION.load(Ordering::Relaxed),
    )
}

pub(super) fn resolve_reduce_motion(choice: ReduceMotion, system: bool) -> bool {
    match choice {
        ReduceMotion::On => true,
        ReduceMotion::Off => false,
        ReduceMotion::System => SYSTEM_REPORTS_MOTION && system,
    }
}

/// How far a transition started at `since` has run, 0 to 1. Reduce Motion lands it at once.
pub fn motion_progress(since: std::time::Instant, secs: f32) -> f32 {
    progress(since.elapsed(), secs, reduce_motion())
}

/// A transition's length, or zero under Reduce Motion.
pub fn motion_length(length: std::time::Duration) -> std::time::Duration {
    if reduce_motion() {
        std::time::Duration::ZERO
    } else {
        length
    }
}

pub(super) fn progress(elapsed: std::time::Duration, secs: f32, still: bool) -> f32 {
    if still || secs <= 0.0 {
        return 1.0;
    }

    (elapsed.as_secs_f32() / secs).min(1.0)
}

pub fn set_reduce_motion(choice: ReduceMotion, cx: &mut App) {
    *REDUCE_MOTION.write().unwrap() = choice;
    palette::set_still(reduce_motion());
    cx.refresh_windows();
}

pub fn note_system_reduces_motion(reduces: bool, cx: &mut App) {
    let was = SYSTEM_REDUCES_MOTION.swap(reduces, Ordering::Relaxed);
    palette::set_still(reduce_motion());
    if was != reduces && reduce_motion_choice() == ReduceMotion::System {
        cx.refresh_windows();
    }
}

/// Five stars or a 0-10 number in half steps, both over the library's 0-100
/// value.
#[derive(Clone, Copy, Default, PartialEq, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(rename_all = "lowercase")]
pub enum RatingStyle {
    #[default]
    Stars,
    Numeric,
}

static RATING_NUMERIC: AtomicBool = AtomicBool::new(false);

pub fn rating_style() -> RatingStyle {
    if RATING_NUMERIC.load(Ordering::Relaxed) {
        RatingStyle::Numeric
    } else {
        RatingStyle::Stars
    }
}

pub fn set_rating_style(style: RatingStyle, cx: &mut App) {
    RATING_NUMERIC.store(style == RatingStyle::Numeric, Ordering::Relaxed);
    cx.refresh_windows();
}

static RATING_DOTS: AtomicBool = AtomicBool::new(false);

pub fn rating_dots() -> bool {
    RATING_DOTS.load(Ordering::Relaxed)
}

pub fn set_rating_dots(on: bool, cx: &mut App) {
    RATING_DOTS.store(on, Ordering::Relaxed);
    cx.refresh_windows();
}

static HIDE_MENUBAR: AtomicBool = AtomicBool::new(false);

pub fn hide_menubar() -> bool {
    HIDE_MENUBAR.load(Ordering::Relaxed)
}

pub fn set_hide_menubar(on: bool, cx: &mut App) {
    HIDE_MENUBAR.store(on, Ordering::Relaxed);
    menu_states_moved(cx);
    cx.refresh_windows();
}

/// Which of the menubar's status-side buttons draw.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(default)]
pub struct MenubarButtons {
    /// The tasks button.
    pub tasks: bool,
    /// The sleep timer button.
    pub sleep: bool,
    /// The rescan button.
    pub rescan: bool,
}

impl Default for MenubarButtons {
    fn default() -> Self {
        MenubarButtons {
            tasks: true,
            sleep: true,
            rescan: true,
        }
    }
}

impl MenubarButtons {
    const TASKS: u8 = 1;
    const SLEEP: u8 = 2;
    const RESCAN: u8 = 4;

    fn to_bits(self) -> u8 {
        ((self.tasks as u8) * Self::TASKS)
            | ((self.sleep as u8) * Self::SLEEP)
            | ((self.rescan as u8) * Self::RESCAN)
    }

    fn from_bits(bits: u8) -> Self {
        MenubarButtons {
            tasks: bits & Self::TASKS != 0,
            sleep: bits & Self::SLEEP != 0,
            rescan: bits & Self::RESCAN != 0,
        }
    }
}

static MENUBAR_BUTTONS: AtomicU8 =
    AtomicU8::new(MenubarButtons::TASKS | MenubarButtons::SLEEP | MenubarButtons::RESCAN);

pub fn menubar_buttons() -> MenubarButtons {
    MenubarButtons::from_bits(MENUBAR_BUTTONS.load(Ordering::Relaxed))
}

pub fn set_menubar_buttons(buttons: MenubarButtons, cx: &mut App) {
    MENUBAR_BUTTONS.store(buttons.to_bits(), Ordering::Relaxed);
    cx.refresh_windows();
}

static FOLD_CASE: AtomicBool = AtomicBool::new(false);

pub fn fold_case() -> bool {
    FOLD_CASE.load(Ordering::Relaxed)
}

pub fn set_fold_case(on: bool) {
    FOLD_CASE.store(on, Ordering::Relaxed);
}

static SHOW_READINGS: AtomicBool = AtomicBool::new(true);

pub fn show_readings() -> bool {
    SHOW_READINGS.load(Ordering::Relaxed)
}

pub fn set_show_readings(on: bool, cx: &mut App) {
    SHOW_READINGS.store(on, Ordering::Relaxed);
    cx.refresh_windows();
}

pub const DEFAULT_LEADING_ZERO: bool = false;

static LEADING_ZERO: AtomicBool = AtomicBool::new(DEFAULT_LEADING_ZERO);

pub fn leading_zero() -> bool {
    LEADING_ZERO.load(Ordering::Relaxed)
}

pub fn set_leading_zero(on: bool, cx: &mut App) {
    LEADING_ZERO.store(on, Ordering::Relaxed);
    for window in cx.windows() {
        window.update(cx, |_, window, _| window.refresh()).ok();
    }
}

static OS_DECORATIONS: AtomicBool = AtomicBool::new(true);

pub fn os_decorations() -> bool {
    OS_DECORATIONS.load(Ordering::Relaxed)
}

pub fn window_decorations() -> WindowDecorations {
    if os_decorations() {
        WindowDecorations::Server
    } else {
        WindowDecorations::Client
    }
}

pub fn set_os_decorations(on: bool) {
    OS_DECORATIONS.store(on, Ordering::Relaxed);
}

static BARE_CHILD_WINDOWS: AtomicBool = AtomicBool::new(false);

pub fn bare_child_windows() -> bool {
    BARE_CHILD_WINDOWS.load(Ordering::Relaxed)
}

pub fn set_bare_child_windows(on: bool) {
    BARE_CHILD_WINDOWS.store(on, Ordering::Relaxed);
}

pub fn child_window_decorations() -> WindowDecorations {
    if !os_decorations() && bare_child_windows() {
        WindowDecorations::Client
    } else {
        WindowDecorations::Server
    }
}

static CHILD_TITLEBAR: AtomicBool = AtomicBool::new(true);

pub fn child_titlebar() -> bool {
    CHILD_TITLEBAR.load(Ordering::Relaxed)
}

pub fn set_child_titlebar(on: bool) {
    CHILD_TITLEBAR.store(on, Ordering::Relaxed);
}

/// Rox's own window buttons: flat icons or macOS traffic lights.
#[derive(Clone, Copy, Default, PartialEq, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(rename_all = "lowercase")]
pub enum ChromeStyle {
    #[default]
    Icons,
    Traffic,
}

/// Which end of the fallback titlebar the buttons sit at.
#[derive(Clone, Copy, Default, PartialEq, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(rename_all = "lowercase")]
pub enum ChromeSide {
    Left,
    #[default]
    Right,
}

static CHROME_STYLE: AtomicU8 = AtomicU8::new(ChromeStyle::Icons as u8);
static CHROME_SIDE: AtomicU8 = AtomicU8::new(ChromeSide::Right as u8);

pub fn chrome_style() -> ChromeStyle {
    match CHROME_STYLE.load(Ordering::Relaxed) {
        1 => ChromeStyle::Traffic,
        _ => ChromeStyle::Icons,
    }
}

pub fn set_chrome_style(style: ChromeStyle) {
    CHROME_STYLE.store(style as u8, Ordering::Relaxed);
}

pub fn chrome_side() -> ChromeSide {
    match CHROME_SIDE.load(Ordering::Relaxed) {
        0 => ChromeSide::Left,
        _ => ChromeSide::Right,
    }
}

pub fn set_chrome_side(side: ChromeSide) {
    CHROME_SIDE.store(side as u8, Ordering::Relaxed);
}

static RESIZE_BORDER: AtomicBool = AtomicBool::new(true);

pub fn resize_border() -> bool {
    RESIZE_BORDER.load(Ordering::Relaxed)
}

pub fn set_resize_border(on: bool) {
    RESIZE_BORDER.store(on, Ordering::Relaxed);
}

pub fn seams() -> bool {
    rox_dock::resizable::seams()
}

pub fn set_seams(on: bool, cx: &mut App) {
    rox_dock::resizable::set_seams(on);
    cx.refresh_windows();
}

pub fn design_mode() -> bool {
    rox_dock::design_mode()
}

pub fn set_design_mode(on: bool, cx: &mut App) {
    rox_dock::set_design_mode(on);
    // As an effect: the window the toggle came from is mid-update, so its handle can't be reached.
    cx.refresh_windows();
    menu_states_moved(cx);
}

pub fn resize_lock() -> bool {
    rox_dock::resize_lock()
}

pub fn set_resize_lock(on: bool, cx: &mut App) {
    rox_dock::set_resize_lock(on);
    cx.refresh_windows();
}

static QUIT_TO_TRAY: AtomicBool = AtomicBool::new(false);

pub fn quit_to_tray() -> bool {
    QUIT_TO_TRAY.load(Ordering::Relaxed)
}

pub fn set_quit_to_tray(on: bool, cx: &mut App) {
    QUIT_TO_TRAY.store(on, Ordering::Relaxed);
    menu_states_moved(cx);
}

static TRACK_NOTIFICATIONS: AtomicBool = AtomicBool::new(false);

pub fn track_notifications() -> bool {
    TRACK_NOTIFICATIONS.load(Ordering::Relaxed)
}

pub fn set_track_notifications(on: bool) {
    TRACK_NOTIFICATIONS.store(on, Ordering::Relaxed);
}

static PLUGINS_ENABLED: AtomicBool = AtomicBool::new(false);

pub fn plugins_enabled() -> bool {
    PLUGINS_ENABLED.load(Ordering::Relaxed)
}

pub fn set_plugins_enabled(on: bool, cx: &mut App) {
    PLUGINS_ENABLED.store(on, Ordering::Relaxed);
    cx.refresh_windows();
}

static PLUGIN_FAVOURITES: AtomicBool = AtomicBool::new(false);

pub fn plugin_favourites() -> bool {
    PLUGIN_FAVOURITES.load(Ordering::Relaxed)
}

pub fn set_plugin_favourites(on: bool, cx: &mut App) {
    PLUGIN_FAVOURITES.store(on, Ordering::Relaxed);
    cx.refresh_windows();
}

static UNKNOWN_PLUGIN: RwLock<Option<String>> = RwLock::new(None);

pub fn unknown_plugin() -> Option<String> {
    UNKNOWN_PLUGIN.read().unwrap().clone()
}

pub fn set_unknown_plugin(id: Option<String>) {
    *UNKNOWN_PLUGIN.write().unwrap() = id;
}

/// Empty entries are dropped, so a stray separator doesn't add the working directory to the search.
pub fn split_folders(text: &str) -> Vec<PathBuf> {
    std::env::split_paths(text.trim())
        .filter_map(|dir| {
            let dir = dir.to_str()?.trim();
            (!dir.is_empty()).then(|| PathBuf::from(dir))
        })
        .collect()
}

static ACOUSTIC_ANALYSIS: AtomicBool = AtomicBool::new(false);

pub fn acoustic_analysis() -> bool {
    ACOUSTIC_ANALYSIS.load(Ordering::Relaxed)
}

pub fn set_acoustic_analysis(on: bool, cx: &mut App) {
    ACOUSTIC_ANALYSIS.store(on, Ordering::Relaxed);
    cx.refresh_windows();
}

static TEMPO_ANALYSIS: AtomicBool = AtomicBool::new(false);

pub fn tempo_analysis() -> bool {
    TEMPO_ANALYSIS.load(Ordering::Relaxed)
}

pub fn set_tempo_analysis(on: bool, cx: &mut App) {
    TEMPO_ANALYSIS.store(on, Ordering::Relaxed);
    cx.refresh_windows();
}

static GAIN_MODE: AtomicU8 = AtomicU8::new(0);

pub fn gain_mode() -> GainModeSetting {
    match GAIN_MODE.load(Ordering::Relaxed) {
        1 => GainModeSetting::Track,
        2 => GainModeSetting::Album,
        _ => GainModeSetting::Off,
    }
}

pub fn set_gain_mode(mode: GainModeSetting, cx: &mut App) {
    GAIN_MODE.store(
        match mode {
            GainModeSetting::Off => 0,
            GainModeSetting::Track => 1,
            GainModeSetting::Album => 2,
        },
        Ordering::Relaxed,
    );
    cx.refresh_windows();
}

static ACOUSTIC_DESCRIBED: AtomicBool = AtomicBool::new(false);

pub fn similarity_ready() -> bool {
    acoustic_analysis() && ACOUSTIC_DESCRIBED.load(Ordering::Relaxed)
}

pub fn set_acoustic_described(described: bool, cx: &mut App) {
    if ACOUSTIC_DESCRIBED.swap(described, Ordering::Relaxed) == described {
        return;
    }
    cx.refresh_windows();
}

static APP_FONT: RwLock<Option<SharedString>> = RwLock::new(None);

pub fn app_font() -> Option<SharedString> {
    APP_FONT.read().unwrap().clone()
}

pub fn set_app_font(font: Option<String>, cx: &mut App) {
    *APP_FONT.write().unwrap() = font.map(SharedString::from);
    cx.refresh_windows();
}
