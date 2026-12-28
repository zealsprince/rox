use gpui::{App, Context, Div, Entity, Window};
use gpui_component::Side;
use gpui_component::menu::{PopupMenu, PopupMenuItem};
use serde::{Deserialize, Serialize};

use crate::panel::{self, AppState};
use rox_design::assets::icons;
use rox_library::cue::TrackKey;
use rox_panel_kit::ui::Rows;

#[derive(Clone, Copy, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum TrackSource {
    #[default]
    Playing,
    Selected,
}

impl TrackSource {
    pub fn resolve(self, state: &AppState, cx: &App) -> Option<TrackKey> {
        match self {
            TrackSource::Playing => state.player.read(cx).now_playing().map(|now| now.key),
            TrackSource::Selected => {
                let id = state.selection.read(cx).tracks().first().copied()?;
                state.library.read(cx).keys_for(&[id]).ok()?.pop()
            }
        }
    }
}

#[derive(Default)]
pub struct ResolvedTrack {
    selected: Option<Option<TrackKey>>,
}

impl ResolvedTrack {
    pub fn invalidate(&mut self) {
        self.selected = None;
    }

    pub fn get(&mut self, source: TrackSource, state: &AppState, cx: &App) -> Option<TrackKey> {
        match source {
            TrackSource::Playing => source.resolve(state, cx),
            TrackSource::Selected => self
                .selected
                .get_or_insert_with(|| source.resolve(state, cx))
                .clone(),
        }
    }
}

pub fn source_flyout<P: 'static>(
    menu: PopupMenu,
    get: impl Fn(&P) -> TrackSource + Clone + 'static,
    panel: &Entity<P>,
    set: impl Fn(&mut P, TrackSource, &mut Context<P>) + Clone + 'static,
    window: &mut Window,
    cx: &mut App,
) -> PopupMenu {
    let panel = panel.clone();
    let submenu = PopupMenu::build(window, cx, move |submenu, _, cx| {
        panel::follow_panel(&panel, cx);
        source_items(submenu.check_side(Side::Right), get, &panel, set)
    });
    menu.item(PopupMenuItem::submenu(
        rox_i18n::t!("source-track"),
        submenu,
    ))
}

fn source_items<P: 'static>(
    mut menu: PopupMenu,
    get: impl Fn(&P) -> TrackSource + Clone + 'static,
    panel: &Entity<P>,
    set: impl Fn(&mut P, TrackSource, &mut Context<P>) + Clone + 'static,
) -> PopupMenu {
    for (label, icon, source) in [
        (
            rox_i18n::t!("source-follow-playing"),
            icons::PLAY,
            TrackSource::Playing,
        ),
        (
            rox_i18n::t!("source-follow-selection"),
            icons::LIST_MUSIC,
            TrackSource::Selected,
        ),
    ] {
        let get = get.clone();
        let set = set.clone();
        menu = menu.item(panel::check_row(
            label,
            Some(icon),
            move |this: &P| get(this) == source,
            move |this, cx| set(this, source, cx),
            panel,
        ));
    }
    menu
}

pub fn source_rows<'a, P: 'static>(
    rows: Rows<'a>,
    current: TrackSource,
    on_pick: impl Fn(&mut P, TrackSource, &mut Context<P>) + Clone + 'static,
    cx: &mut Context<P>,
) -> Rows<'a> {
    rows.keyed(
        "source-track",
        &["playing", "selected", "selection", "follow"],
        source_choices(current, on_pick, cx),
    )
}

pub fn source_choices<P: 'static>(
    current: TrackSource,
    on_pick: impl Fn(&mut P, TrackSource, &mut Context<P>) + Clone + 'static,
    cx: &mut Context<P>,
) -> Div {
    panel::choices_shared(
        &[
            (rox_i18n::t!("source-playing"), TrackSource::Playing),
            (rox_i18n::t!("source-selected"), TrackSource::Selected),
        ],
        current,
        on_pick,
        cx,
    )
}
