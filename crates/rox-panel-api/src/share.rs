//! Sending a panel out of rox to another program on this computer, and the second instance of a
//! panel that does the drawing for it. The app installs a [`Host`]; with none, nothing here shows.
//!
//! A panel's chrome holds only a random key. What the key sends, and whether, lives in a file on
//! this computer, so a workspace from somewhere else can't start sending.

use std::cell::Cell;
use std::collections::HashSet;
use std::rc::Rc;
use std::sync::Mutex;

use gpui::{App, EntityId, Global, IntoElement as _, SharedString};
use serde::{Deserialize, Serialize};

pub const SCALES: std::ops::RangeInclusive<u32> = 100..=400;

pub const NAME_MAX: usize = 64;

/// The picture's width and height, in pixels. Past 8192 the other side may not open it.
pub const SIDES: std::ops::RangeInclusive<u32> = 16..=8192;

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct SendConfig {
    pub on: bool,
    pub name: String,
    /// The picture's size in pixels.
    pub width: u32,
    pub height: u32,
    /// Percent: 200 draws the panel at twice its size inside the same picture.
    pub scale: u32,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum SendState {
    Off,
    Starting,
    /// Sending, under the name the other side gave it, which can differ from the one asked for.
    Live(SharedString),
    Stopped(SharedString),
}

pub trait Host: 'static {
    /// The sending system's name, such as "Spout": a proper noun, never translated.
    fn system(&self) -> &'static str;

    /// Whether a panel of this kind can be sent without anything happening twice.
    fn sendable(&self, panel: &str) -> bool;

    fn config(&self, key: &str) -> Option<SendConfig>;

    fn set(&self, key: &str, config: SendConfig, cx: &mut App);

    fn state(&self, key: &str) -> SendState;
}

struct Installed(Rc<dyn Host>);

impl Global for Installed {}

pub fn install(host: Rc<dyn Host>, cx: &mut App) {
    cx.set_global(Installed(host));
}

/// None on a system with nothing to send to.
pub fn host(cx: &App) -> Option<Rc<dyn Host>> {
    cx.try_global::<Installed>().map(|host| host.0.clone())
}

/// 128 random bits, as hex.
pub fn new_key() -> String {
    let mut bytes = [0u8; 16];
    getrandom::fill(&mut bytes).unwrap_or_else(|_| {
        let nanos = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.as_nanos())
            .unwrap_or_default();
        bytes = nanos.to_le_bytes();
    });
    bytes.iter().map(|b| format!("{b:02x}")).collect()
}

/// A key is only ever 32 lowercase hex digits, so one from a file can't name a path.
pub fn valid_key(key: &str) -> bool {
    key.len() == 32 && key.bytes().all(|b| matches!(b, b'0'..=b'9' | b'a'..=b'f'))
}

static SEEN: Mutex<Option<std::collections::HashMap<String, [u32; 2]>>> = Mutex::new(None);

/// The size in device pixels a panel with this key last drew at in rox's own windows.
pub fn seen_size(key: &str) -> Option<[u32; 2]> {
    SEEN.lock()
        .unwrap_or_else(|e| e.into_inner())
        .as_ref()?
        .get(key)
        .copied()
}

/// An invisible child of a keyed panel that notes the size it drew at. The sent instance draws
/// under `palette::cleared` and leaves the note alone.
pub(crate) fn size_probe(key: &str) -> gpui::AnyElement {
    use gpui::{Styled as _, canvas};

    let key = key.to_string();
    canvas(
        move |bounds, window, _| {
            if rox_design::palette::is_cleared() {
                return;
            }

            let scale = window.scale_factor();
            let size = [
                (f32::from(bounds.size.width) * scale).round() as u32,
                (f32::from(bounds.size.height) * scale).round() as u32,
            ];
            let mut seen = SEEN.lock().unwrap_or_else(|e| e.into_inner());
            seen.get_or_insert_with(Default::default)
                .insert(key.clone(), size);
        },
        |_, _, _, _| {},
    )
    .absolute()
    .top_0()
    .left_0()
    .size_full()
    .into_any_element()
}

static MIRROR_WINDOWS: Mutex<Vec<u64>> = Mutex::new(Vec::new());

/// The hidden windows sent panels draw in. Anything that walks every window and would change one
/// (decorations, post shaders, toasts) or list one (window lists) skips these.
pub fn note_mirror_window(window: gpui::WindowId, on: bool) {
    let id = window.as_u64();
    let mut windows = MIRROR_WINDOWS.lock().unwrap_or_else(|e| e.into_inner());
    windows.retain(|held| *held != id);
    if on {
        windows.push(id);
    }
}

pub fn mirror_window(window: gpui::WindowId) -> bool {
    MIRROR_WINDOWS
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .contains(&window.as_u64())
}

static MIRRORS: Mutex<Option<HashSet<EntityId>>> = Mutex::new(None);

thread_local! {
    static BUILDING: Cell<bool> = const { Cell::new(false) };
}

/// Runs `f` with [`mirrored`] true, for building a sent panel's second instance.
pub fn building<R>(f: impl FnOnce() -> R) -> R {
    BUILDING.with(|flag| {
        let prior = flag.replace(true);
        let out = f();
        flag.set(prior);
        out
    })
}

pub fn note_mirror(id: EntityId) {
    let mut mirrors = MIRRORS.lock().unwrap_or_else(|e| e.into_inner());
    mirrors.get_or_insert_with(HashSet::new).insert(id);
}

pub fn forget_mirror(id: EntityId) {
    let mut mirrors = MIRRORS.lock().unwrap_or_else(|e| e.into_inner());
    if let Some(mirrors) = mirrors.as_mut() {
        mirrors.remove(&id);
    }
}

/// True for the second instance of a sent panel, and while one is being built. Such a panel
/// shows what the first one has and does nothing of its own: no lookups, no saves, no requests.
pub fn mirrored(id: EntityId) -> bool {
    if BUILDING.with(Cell::get) {
        return true;
    }

    MIRRORS
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .as_ref()
        .is_some_and(|mirrors| mirrors.contains(&id))
}

/// The frame rate a visual draws at. A sent one ignores Lower in the Background, since the
/// program it's sent to is usually the one in front.
pub fn fps(id: EntityId, panel: Option<u32>) -> Option<u32> {
    use rox_core::settings::visuals;

    if mirrored(id) {
        return visuals::lowest(panel, visuals::app_limit(), None).map(|cap| cap.fps);
    }
    crate::pace::fps(panel)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn keys_are_hex_and_differ() {
        let (a, b) = (new_key(), new_key());
        assert!(valid_key(&a) && valid_key(&b));
        assert_ne!(a, b);
        assert!(!valid_key("../../etc"));
        assert!(!valid_key(&a.to_uppercase()));
    }
}
