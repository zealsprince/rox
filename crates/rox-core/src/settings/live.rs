use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, AtomicU8, Ordering};
use std::sync::{Mutex, PoisonError, RwLock};

use gpui::{App, SharedString, WindowAppearance, WindowDecorations};
use serde::{Deserialize, Serialize};

use rox_design::palette;

use super::{GainModeSetting, VOLUME_BOOST_MAX, declared};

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

/// The choice last applied, None until the first. The locale alone can't tell "system" apart
/// from picking the language the system already speaks.
static LANGUAGE: Mutex<Option<Option<String>>> = Mutex::new(None);

/// False when it already ran in that language.
pub fn set_language(language: Option<&str>, cx: &mut App) -> bool {
    let chosen = Some(language.map(str::to_string));
    {
        let mut running = LANGUAGE.lock().unwrap_or_else(PoisonError::into_inner);
        if *running == chosen {
            return false;
        }
        *running = chosen;
    }

    speak(language, cx);
    true
}

/// `set_language` for when the languages there are to pick changed, which can change the text
/// under a choice that stays the same.
pub fn reset_language(language: Option<&str>, cx: &mut App) {
    *LANGUAGE.lock().unwrap_or_else(PoisonError::into_inner) = Some(language.map(str::to_string));
    speak(language, cx);
}

fn speak(language: Option<&str>, cx: &mut App) {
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

pub(super) fn menu_states_moved(cx: &mut App) {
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

/// Five whole stars, five stars in halves, or a 0-10 number in half steps, all
/// over the library's 0-100 value.
#[derive(Clone, Copy, Default, PartialEq, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(rename_all = "lowercase")]
pub enum RatingStyle {
    #[default]
    Stars,
    HalfStars,
    Numeric,
}

pub fn rating_style() -> RatingStyle {
    declared::RATING_STYLE.now()
}

pub fn rating_dots() -> bool {
    declared::RATING_DOTS.now()
}

pub fn hide_menubar() -> bool {
    declared::HIDE_MENUBAR.now()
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

pub fn fold_case() -> bool {
    declared::FOLD_CASE.now()
}

pub fn nameless_last() -> bool {
    declared::NAMELESS_LAST.now()
}

pub fn show_readings() -> bool {
    declared::SHOW_READINGS.now()
}

pub const DEFAULT_LEADING_ZERO: bool = false;

pub fn leading_zero() -> bool {
    declared::LEADING_ZERO.now()
}

pub fn os_decorations() -> bool {
    declared::OS_DECORATIONS.now()
}

pub fn window_decorations() -> WindowDecorations {
    if os_decorations() {
        WindowDecorations::Server
    } else {
        WindowDecorations::Client
    }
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

/// How large everything in the main windows draws. Fixed steps, so a skin made of pixels stays on
/// whole ones on a 1x or 2x display.
#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize, schemars::JsonSchema)]
pub enum UiScale {
    #[serde(rename = "50%")]
    Half,
    #[default]
    #[serde(rename = "100%")]
    Full,
    #[serde(rename = "150%")]
    OneAndHalf,
    #[serde(rename = "200%")]
    Double,
}

impl UiScale {
    pub const SMALLEST: UiScale = UiScale::Half;

    pub fn factor(self) -> f32 {
        match self {
            UiScale::Half => 0.5,
            UiScale::Full => 1.0,
            UiScale::OneAndHalf => 1.5,
            UiScale::Double => 2.0,
        }
    }

    fn doubled(self) -> UiScale {
        match self {
            UiScale::Half => UiScale::Full,
            UiScale::Full | UiScale::OneAndHalf | UiScale::Double => UiScale::Double,
        }
    }
}

/// The user's own pick, or the workspace's where there isn't one.
pub fn ui_scale() -> f32 {
    declared::UI_SCALE
        .now()
        .unwrap_or(declared::DEFAULT_UI_SCALE.now())
        .factor()
}

/// Whether the main windows draw larger than the workspace asks for.
pub fn double_size() -> bool {
    ui_scale() > declared::DEFAULT_UI_SCALE.now().factor()
}

/// The pick that turns double size on or off. Off is no pick at all, so one workspace's small
/// scale never follows the user into the next.
pub fn double_size_flipped() -> Option<UiScale> {
    flipped(declared::DEFAULT_UI_SCALE.now(), double_size())
}

fn flipped(asked: UiScale, doubled: bool) -> Option<UiScale> {
    (!doubled).then(|| asked.doubled())
}

/// Where toasts stack in a window.
#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum ToastPlace {
    TopLeft,
    TopCenter,
    TopRight,
    BottomLeft,
    BottomCenter,
    #[default]
    BottomRight,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum ToastSide {
    Left,
    Center,
    Right,
}

impl ToastPlace {
    fn of(top: bool, side: ToastSide) -> Self {
        match (top, side) {
            (true, ToastSide::Left) => ToastPlace::TopLeft,
            (true, ToastSide::Center) => ToastPlace::TopCenter,
            (true, ToastSide::Right) => ToastPlace::TopRight,
            (false, ToastSide::Left) => ToastPlace::BottomLeft,
            (false, ToastSide::Center) => ToastPlace::BottomCenter,
            (false, ToastSide::Right) => ToastPlace::BottomRight,
        }
    }

    pub fn is_top(self) -> bool {
        matches!(
            self,
            ToastPlace::TopLeft | ToastPlace::TopCenter | ToastPlace::TopRight
        )
    }

    pub fn side(self) -> ToastSide {
        match self {
            ToastPlace::TopLeft | ToastPlace::BottomLeft => ToastSide::Left,
            ToastPlace::TopCenter | ToastPlace::BottomCenter => ToastSide::Center,
            ToastPlace::TopRight | ToastPlace::BottomRight => ToastSide::Right,
        }
    }

    pub fn at_top(self, top: bool) -> Self {
        Self::of(top, self.side())
    }

    pub fn on_side(self, side: ToastSide) -> Self {
        Self::of(self.is_top(), side)
    }
}

/// Which end of the fallback titlebar the buttons sit at.
#[derive(Clone, Copy, Default, PartialEq, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(rename_all = "lowercase")]
pub enum ChromeSide {
    Left,
    #[default]
    Right,
}

pub fn chrome_style() -> ChromeStyle {
    declared::CHROME_STYLE.now()
}

pub fn chrome_side() -> ChromeSide {
    declared::CHROME_SIDE.now()
}

pub fn resize_border() -> bool {
    declared::RESIZE_BORDER.now()
}

pub fn seams() -> bool {
    declared::SEAMS.now()
}

pub fn design_mode() -> bool {
    declared::DESIGN_MODE.now()
}

pub fn resize_lock() -> bool {
    declared::RESIZE_LOCK.now()
}

pub fn panel_dragged() -> bool {
    declared::PANEL_DRAGGED.now()
}

pub fn quit_to_tray() -> bool {
    declared::QUIT_TO_TRAY.now()
}

pub fn track_notifications() -> bool {
    declared::TRACK_NOTIFICATIONS.now()
}

/// The loudest any control may set. Past 100% is boost, and only with the setting on.
pub fn volume_ceiling() -> f32 {
    if declared::VOLUME_BOOST.now() {
        VOLUME_BOOST_MAX
    } else {
        1.0
    }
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

/// False when it already ran that way.
pub fn set_acoustic_analysis(on: bool, cx: &mut App) -> bool {
    if ACOUSTIC_ANALYSIS.swap(on, Ordering::Relaxed) == on {
        return false;
    }

    cx.refresh_windows();
    true
}

static TEMPO_ANALYSIS: AtomicBool = AtomicBool::new(false);

pub fn tempo_analysis() -> bool {
    TEMPO_ANALYSIS.load(Ordering::Relaxed)
}

/// False when it already ran that way.
pub fn set_tempo_analysis(on: bool, cx: &mut App) -> bool {
    if TEMPO_ANALYSIS.swap(on, Ordering::Relaxed) == on {
        return false;
    }

    cx.refresh_windows();
    true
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

/// The family rox's text draws in: the app font setting's pick, or the OS interface font when
/// it's left unset.
pub fn app_font() -> SharedString {
    rox_design::fonts::family()
}

/// The app font setting as saved, None at the default.
pub fn app_font_choice() -> Option<SharedString> {
    rox_design::fonts::chosen()
}

pub fn set_app_font(font: Option<String>, cx: &mut App) {
    rox_design::fonts::set_chosen(font.map(SharedString::from), cx);
}

/// The display font setting as saved, None at the default.
pub fn display_font_choice() -> Option<SharedString> {
    rox_design::fonts::display_chosen()
}

pub fn set_display_font(font: Option<String>, cx: &mut App) {
    rox_design::fonts::set_display_chosen(font.map(SharedString::from), cx);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn double_size_switches_off_to_no_pick_at_all() {
        assert_eq!(flipped(UiScale::Half, false), Some(UiScale::Full));
        assert_eq!(flipped(UiScale::Full, false), Some(UiScale::Double));
        assert_eq!(flipped(UiScale::Half, true), None);
    }
}
