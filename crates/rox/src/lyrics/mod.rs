pub mod edit;
pub mod matcher;

use gpui::{App, Entity, Global, WeakEntity};

use rox_library::lyrics::Subject;
use rox_panels::lyrics::LyricsPanel;
use rox_services::catalog::Library;

#[derive(Default)]
struct Watchers(Vec<WeakEntity<LyricsPanel>>);

impl Global for Watchers {}

pub fn watch(panel: WeakEntity<LyricsPanel>, cx: &mut App) {
    let watchers = cx.default_global::<Watchers>();
    watchers.0.retain(|w| w.upgrade().is_some());
    if watchers
        .0
        .iter()
        .any(|w| w.entity_id() == panel.entity_id())
    {
        return;
    }
    watchers.0.push(panel);
}

pub fn saved(subject: &Subject, library: &Entity<Library>, cx: &mut App) {
    library.update(cx, |library, cx| library.lyrics_saved(subject, cx));
    show(subject, cx);
}

/// Has the Lyrics panels on this subject read its sheet again.
pub fn show(subject: &Subject, cx: &mut App) {
    poke(cx, |panel, cx| panel.reload(subject, cx));
}

pub fn preview(subject: &Subject, text: Option<&str>, cx: &mut App) {
    poke(cx, |panel, cx| panel.set_preview(subject, text, cx));
}

fn poke(cx: &mut App, mut f: impl FnMut(&mut LyricsPanel, &mut gpui::Context<LyricsPanel>)) {
    let watchers = std::mem::take(&mut cx.default_global::<Watchers>().0);
    let mut alive = Vec::with_capacity(watchers.len());
    for panel in watchers {
        if panel.update(cx, &mut f).is_ok() {
            alive.push(panel);
        }
    }

    let watchers = cx.default_global::<Watchers>();
    alive.append(&mut watchers.0);
    watchers.0 = alive;
}
