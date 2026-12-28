use std::collections::HashSet;
use std::time::{Duration, Instant};

use gpui::{
    AnyElement, App, Div, Entity, EntityId, IntoElement, Modifiers, Pixels, ScrollStrategy,
    SharedString, WeakEntity, div, prelude::*, px,
};
use gpui_component::VirtualListScrollHandle;
use rox_dock::TabPanel;
use rox_library::cue::TrackKey;
use rox_library::order::{Mark, Order, Units};
use rox_library::projection::{FilterSet, Projection};

use crate::design::{palette, tokens};
use crate::panel::{self, AppState, FlickState, RailLabel, ResumeIdle, ScrubState};
use crate::player::Player;
use crate::query::search::SearchBox;

/// How long after the user's own scroll a Select Playing pick leaves the view where it is.
pub(crate) const HANDS_ON: Duration = Duration::from_secs(3);

/// The runtime state the album, genre and artist grids share. None of it is persisted: each
/// panel's config keeps its own fields, since moving or renaming one would need a migration.
pub(crate) struct GridCore {
    /// The panel holding this core, for repaints from code that only has an `App`.
    pub(crate) entity: EntityId,
    pub(crate) letters: Vec<(RailLabel, usize)>,
    pub(crate) letter_hold: Option<usize>,
    pub(crate) selected: HashSet<usize>,
    pub(crate) anchor: Option<usize>,
    pub(crate) cursor: Option<usize>,
    pub(crate) hovered: Option<usize>,
    /// The dock caches panels, so a resize repaints without re-rendering.
    pub(crate) cross: Pixels,
    pub(crate) caption_scale: f32,
    pub(crate) scroll: VirtualListScrollHandle,
    pub(crate) flick: FlickState,
    pub(crate) glide_to: Option<usize>,
    pub(crate) restore: Option<usize>,
    pub(crate) last_tick: Instant,
    pub(crate) resume_idle: ResumeIdle,
    pub(crate) playing_key: Option<TrackKey>,
    pub(crate) playing_ix: Option<usize>,
    pub(crate) playing: bool,
    /// The track changed under Select Playing and the grid hasn't picked the new tile yet.
    pub(crate) select_due: bool,
    /// A picked tile to glide to once the grid knows how many lanes it has.
    pub(crate) follow_cell: Option<usize>,
    /// The tile in `follow_cell` is put in place without the glide.
    place_cell: bool,
    /// When the user last scrolled, pressed or typed in the grid.
    pub(crate) handled_at: Option<Instant>,
    pub(crate) dim_fading: bool,
    pub(crate) tile_scrub: ScrubState,
    pub(crate) rounding_scrub: ScrubState,
    pub(crate) gap_scrub: ScrubState,
    pub(crate) dim_scrub: ScrubState,
    pub(crate) value_edit: panel::ValueEdit,
    pub(crate) error: Option<SharedString>,
    pub(crate) resync_box: bool,
    pub(crate) selection_ids: Vec<i64>,
    pub(crate) type_ahead: String,
    pub(crate) type_ahead_at: Option<Instant>,
    pub(crate) tab_panel: Option<WeakEntity<TabPanel>>,
}

impl GridCore {
    pub(crate) fn new(entity: EntityId, restore: Option<usize>, selection_ids: Vec<i64>) -> Self {
        Self {
            entity,
            letters: Vec::new(),
            letter_hold: None,
            selected: HashSet::new(),
            anchor: None,
            cursor: None,
            hovered: None,
            cross: px(0.),
            caption_scale: 1.,
            scroll: VirtualListScrollHandle::new(),
            flick: FlickState::default(),
            glide_to: None,
            restore,
            last_tick: Instant::now(),
            resume_idle: ResumeIdle::default(),
            playing_key: None,
            playing_ix: None,
            playing: false,
            select_due: false,
            follow_cell: None,
            place_cell: false,
            handled_at: None,
            dim_fading: false,
            tile_scrub: ScrubState::default(),
            rounding_scrub: ScrubState::default(),
            gap_scrub: ScrubState::default(),
            dim_scrub: ScrubState::default(),
            value_edit: panel::ValueEdit::default(),
            error: None,
            resync_box: false,
            selection_ids,
            type_ahead: String::new(),
            type_ahead_at: None,
            tab_panel: None,
        }
    }

    pub(crate) fn refresh_title_bar(&self, cx: &mut App) {
        if let Some(tabs) = self.tab_panel.as_ref().and_then(|tabs| tabs.upgrade()) {
            tabs.update(cx, |_, cx| cx.notify());
        }
    }

    pub(crate) fn clear_type_ahead(&mut self, cx: &mut App) -> bool {
        if self.type_ahead.is_empty() {
            return false;
        }

        self.type_ahead.clear();
        self.type_ahead_at = None;
        cx.notify(self.entity);
        true
    }

    pub(crate) fn scroll_to_cell(&mut self, ix: usize, lanes: usize, cx: &mut App) {
        self.letter_hold = None;
        self.scroll_to_cell_with(ix, ScrollStrategy::Center, lanes, cx);
    }

    pub(crate) fn scroll_to_letter(&mut self, ix: usize, lanes: usize, cx: &mut App) {
        self.letter_hold = Some(ix);
        self.scroll_to_cell_with(ix, ScrollStrategy::Top, lanes, cx);
    }

    fn scroll_to_cell_with(
        &mut self,
        ix: usize,
        strategy: ScrollStrategy,
        lanes: usize,
        cx: &mut App,
    ) {
        self.glide_to = None;
        self.restore = None;
        let line = ix / lanes;

        // A plain scroll to Top only brings a line into view, so a line below the view
        // lands on the bottom edge. The strict one pins it to the top, and centers the
        // same either way.
        self.scroll.scroll_to_item_strict(line, strategy);
        cx.notify(self.entity);
    }

    /// The scroll anchors that no longer hold once the wall turns or reflows.
    pub(crate) fn reshape(&mut self) {
        self.glide_to = None;
        self.restore = None;
        self.cross = px(0.);
    }

    /// What Enter plays: the selection when it holds more than one tile, else the cursor's.
    pub(crate) fn cursor_targets(&self) -> Vec<usize> {
        let ixs = self.sorted_selection();
        if ixs.len() > 1 {
            return ixs;
        }

        self.cursor
            .or_else(|| ixs.first().copied())
            .into_iter()
            .collect()
    }

    pub(crate) fn cursor_step(&self, delta: isize, len: usize) -> Option<usize> {
        if len == 0 {
            return None;
        }

        Some(match self.cursor {
            None if delta >= 0 => 0,
            None => len - 1,
            Some(cursor) => (cursor as isize + delta).clamp(0, len as isize - 1) as usize,
        })
    }

    /// Plays the tiles' tracks. `name` is the tile's own when it's one.
    pub(crate) fn play_ids(
        &mut self,
        ids: &[i64],
        name: Option<String>,
        state: &AppState,
        cx: &mut App,
    ) {
        let result = state.library.read(cx).keys_for(ids);
        match result {
            Ok(keys) => {
                self.error = None;
                state.player.update(cx, |player, cx| {
                    player.play_whole(keys, cx);
                    if let Some(name) = name {
                        player.set_played_from(name);
                    }
                });
            }
            Err(e) => {
                self.error = Some(crate::catalog::read_failed(e));
                cx.notify(self.entity);
            }
        }
    }

    /// True when the playing track changed, for the panel to find its cell.
    pub(crate) fn sync_playing(&mut self, player: &Entity<Player>, cx: &mut App) -> bool {
        let (playing, path) = {
            let player = player.read(cx);
            (player.is_playing(), player.now_playing().map(|now| now.key))
        };
        if playing != self.playing {
            self.playing = playing;
            self.dim_fading = true;
            cx.notify(self.entity);
        }
        if path == self.playing_key {
            return false;
        }

        self.playing_key = path;
        self.dim_fading = true;
        true
    }

    /// Notes the user's own hands on the grid. It also drops a pick still waiting for the
    /// playing tile, since the user picks freely until the next track change.
    pub(crate) fn touch(&mut self) {
        self.handled_at = Some(Instant::now());
        self.select_due = false;
    }

    pub(crate) fn hands_on(&self) -> bool {
        self.handled_at.is_some_and(|at| at.elapsed() < HANDS_ON)
    }

    /// Picks the playing tile for Select Playing. False while nothing is due or the playing
    /// tile isn't placed yet, which keeps it due. Nothing playing drops it and leaves the
    /// selection alone.
    pub(crate) fn pick_playing(&mut self) -> bool {
        if !self.select_due {
            return false;
        }
        if self.playing_key.is_none() {
            self.select_due = false;
            return false;
        }
        let Some(ix) = self.playing_ix else {
            return false;
        };

        self.select_due = false;
        self.select_only(ix);
        // A user mid-scroll keeps the view they scrolled to.
        if !self.hands_on() {
            self.follow_cell = Some(ix);
        }
        true
    }

    /// Has the grid come on screen with the playing tile in place.
    pub(crate) fn open_on_playing(&mut self) {
        self.select_due = false;
        self.glide_to = None;
        self.follow_cell = self.playing_ix;
        self.place_cell = true;
    }

    /// Scrolls to a picked tile once the grid has been laid out.
    pub(crate) fn settle_follow(&mut self, lanes: usize) {
        if self.cross <= px(0.) {
            return;
        }
        if let Some(ix) = self.follow_cell.take() {
            self.letter_hold = None;
            self.restore = None;

            let line = ix / lanes.max(1);
            if std::mem::take(&mut self.place_cell) {
                self.scroll
                    .scroll_to_item_strict(line, ScrollStrategy::Center);
            } else {
                self.glide_to = Some(line);
            }
        }
    }

    pub(crate) fn follow(&mut self, lanes: usize, cx: &mut App) {
        let Some(cell_ix) = self.playing_ix else {
            return;
        };

        self.glide_to_cell(cell_ix, lanes, cx);
    }

    pub(crate) fn glide_to_cell(&mut self, ix: usize, lanes: usize, cx: &mut App) {
        self.letter_hold = None;
        self.glide_to = Some(ix / lanes);
        cx.notify(self.entity);
    }

    pub(crate) fn sorted_selection(&self) -> Vec<usize> {
        let mut ixs: Vec<usize> = self.selected.iter().copied().collect();
        ixs.sort_unstable();
        ixs
    }

    pub(crate) fn select_only(&mut self, ix: usize) {
        self.selected = HashSet::from([ix]);
        self.anchor = Some(ix);
        self.cursor = Some(ix);
    }

    /// Where a type-ahead search starts from.
    pub(crate) fn type_anchor(&self) -> Option<usize> {
        self.selected.iter().copied().min().or(self.anchor)
    }

    /// False when `ix` is past the last of `len` tiles, leaving the selection alone.
    pub(crate) fn set_cursor(&mut self, ix: usize, extend: bool, len: usize) -> bool {
        if ix >= len {
            return false;
        }

        self.cursor = Some(ix);
        if extend {
            let anchor = self.anchor.unwrap_or(ix);
            let (lo, hi) = (anchor.min(ix), anchor.max(ix));
            self.selected = (lo..=hi).collect();
            self.anchor = Some(anchor);
        } else {
            self.selected = HashSet::from([ix]);
            self.anchor = Some(ix);
        }
        true
    }

    /// `toggle_single` lets a plain click on the only selected tile clear it, as the genre and
    /// artist grids do; the album grid keeps it selected.
    pub(crate) fn select(&mut self, ix: usize, modifiers: Modifiers, toggle_single: bool) {
        self.cursor = Some(ix);
        if modifiers.shift {
            let anchor = self.anchor.unwrap_or(ix);
            let (lo, hi) = (anchor.min(ix), anchor.max(ix));
            if modifiers.secondary() {
                self.selected.extend(lo..=hi);
            } else {
                self.selected = (lo..=hi).collect();
            }
            if self.anchor.is_none() {
                self.anchor = Some(anchor);
            }
        } else if modifiers.secondary() {
            if !self.selected.insert(ix) {
                self.selected.remove(&ix);
            }
            self.anchor = Some(ix);
        } else {
            if toggle_single && self.selected.len() == 1 && self.selected.contains(&ix) {
                self.selected.clear();
            } else {
                self.selected = HashSet::from([ix]);
            }
            self.anchor = Some(ix);
        }
    }

    /// False when nothing was selected.
    pub(crate) fn deselect(&mut self) -> bool {
        if self.selected.is_empty() {
            return false;
        }

        self.selected.clear();
        self.anchor = None;
        self.cursor = None;
        true
    }

    pub(crate) fn letter_active(&self, first: usize) -> usize {
        self.letters
            .iter()
            .rposition(|&(_, ix)| ix <= first)
            .unwrap_or(0)
    }
}

pub(crate) fn rail_frame(rail: Div, horizontal: bool, start: bool) -> Div {
    if horizontal {
        div()
            .flex_none()
            .w_full()
            .py(px(2.))
            .map(|d| {
                if start {
                    d.border_b_1()
                } else {
                    d.border_t_1()
                }
            })
            .border_color(palette::border())
            .child(rail)
    } else {
        div()
            .flex_none()
            .h_full()
            .px(px(2.))
            .map(|d| {
                if start {
                    d.border_r_1()
                } else {
                    d.border_l_1()
                }
            })
            .border_color(palette::border())
            .child(rail)
    }
}

/// Which cell holds the row at `view_ix`, `run` giving a cell's start in the view and its
/// length. A scan, not a binary search on the starts: any order but base moves the tiles.
pub(crate) fn cell_holding<T>(
    cells: &[T],
    view_ix: usize,
    run: impl Fn(&T) -> (usize, u32),
) -> Option<usize> {
    cells.iter().position(|cell| {
        let (start, len) = run(cell);

        (start..start + len as usize).contains(&view_ix)
    })
}

/// How many albums `rows` hold, counting each stretch of one album once.
pub(crate) fn albums_among(projection: &Projection, rows: &[u32]) -> u32 {
    let mut albums = 0;
    let mut last = None;

    for &row in rows {
        let album = projection.album[row as usize];
        if last != Some(album) {
            albums += 1;
            last = Some(album);
        }
    }

    albums
}

/// The one source `rows` come from, `sources` giving each row's. None when they come from
/// several.
pub(crate) fn only_source(sources: &[u32], rows: &[u32]) -> Option<u32> {
    let (first, rest) = rows.split_first()?;
    let source = sources[*first as usize];

    rest.iter()
        .all(|&row| sources[row as usize] == source)
        .then_some(source)
}

/// The jump rail over tiles of `units` in `order`, `tiles` being each tile's unit as the
/// tiles run. An order with no scale to mark gives none.
pub(crate) fn rail(
    units: &Units,
    projection: &Projection,
    order: &Order,
    tiles: impl Iterator<Item = u32>,
) -> Vec<(RailLabel, usize)> {
    units
        .marks(projection, order, tiles, rox_core::fmt::year_month)
        .into_iter()
        .map(|(mark, first)| (rail_label(mark), first))
        .collect()
}

fn rail_label(mark: Mark) -> RailLabel {
    match mark {
        Mark::Letter(letter) => RailLabel::Text(letter.into()),

        Mark::Year(year) | Mark::Decade(year) => RailLabel::Text(year.to_string().into()),

        Mark::Month(month) => RailLabel::Text(format!("{month:02}").into()),

        Mark::Stars(stars) => RailLabel::Stars(stars),

        Mark::Unrated => RailLabel::Text("-".into()),

        Mark::Unknown => RailLabel::Text("?".into()),
    }
}

/// Which rows a search and a filter leave, by row number. `None` when they leave them all.
pub fn hits(projection: &Projection, query: &str, filter: &FilterSet) -> Option<Vec<bool>> {
    let mask = projection.filter_mask(filter);
    if query.is_empty() {
        return mask;
    }

    let mut hit = vec![false; projection.len()];
    for row in projection.search(query) {
        hit[row as usize] = mask.as_ref().is_none_or(|mask| mask[row as usize]);
    }

    Some(hit)
}

/// A panel's search box for the tab strip. Where the strip doesn't carry the panel, `search_row`
/// draws the same box as the panel's own row instead.
pub(crate) fn search_suffix(
    shown: bool,
    search: &Entity<SearchBox>,
    cx: &mut App,
) -> Option<impl IntoElement + use<>> {
    header_suffix(shown, search, None, cx)
}

pub(crate) fn search_row(
    shown: bool,
    tab_panel: &Option<WeakEntity<TabPanel>>,
    panel: EntityId,
    search: &Entity<SearchBox>,
    cx: &mut App,
) -> Option<impl IntoElement + use<>> {
    header_row(shown, tab_panel, panel, search, None, cx)
}

/// What a panel puts in the tab strip: its search box when that's shown, then its order
/// button when it has one. Where the strip doesn't carry the panel, `header_row` draws the
/// same two as the panel's own row instead.
pub(crate) fn header_suffix(
    search_shown: bool,
    search: &Entity<SearchBox>,
    order: Option<AnyElement>,
    cx: &mut App,
) -> Option<impl IntoElement + use<>> {
    if !search_shown && order.is_none() {
        return None;
    }

    Some(
        div()
            .flex()
            .flex_row()
            .items_center()
            .gap(tokens::SPACE_SM)
            .when(search_shown, |d| {
                d.child(
                    search
                        .update(cx, |search, cx| search.element(cx))
                        .w(px(180.)),
                )
            })
            .children(order),
    )
}

pub(crate) fn header_row(
    search_shown: bool,
    tab_panel: &Option<WeakEntity<TabPanel>>,
    panel: EntityId,
    search: &Entity<SearchBox>,
    order: Option<AnyElement>,
    cx: &mut App,
) -> Option<impl IntoElement + use<>> {
    if !panel::draws_own_header(tab_panel, panel, cx) {
        return None;
    }
    if !search_shown && order.is_none() {
        return None;
    }

    Some(
        div()
            .flex_none()
            .h(px(36.))
            .px(tokens::SPACE_SM)
            .flex()
            .flex_row()
            .items_center()
            .gap(tokens::SPACE_SM)
            .bg(palette::bg_toolbar())
            .border_b_1()
            .border_color(palette::border())
            .child(div().flex_1().min_w_0().when(search_shown, |d| {
                d.child(search.update(cx, |search, cx| search.element(cx)))
            }))
            .children(order),
    )
}

#[cfg(test)]
mod tests {
    use std::path::PathBuf;
    use std::time::{Duration, Instant};

    use gpui::{EntityId, px};

    use super::{GridCore, HANDS_ON, only_source};

    #[test]
    fn an_album_has_a_source_only_when_all_its_tracks_share_it() {
        let sources = [0, 7, 7, 0];

        assert_eq!(only_source(&sources, &[1, 2]), Some(7));
        assert_eq!(only_source(&sources, &[2]), Some(7));
        assert_eq!(only_source(&sources, &[0, 1, 2]), None);
        assert_eq!(only_source(&sources, &[]), None);
    }

    fn core() -> GridCore {
        let mut core = GridCore::new(EntityId::from(1u64), None, Vec::new());
        core.playing_key = Some(PathBuf::from("/music/a.flac").into());
        core.playing_ix = Some(5);
        core.select_due = true;
        core
    }

    #[test]
    fn a_due_pick_selects_the_playing_tile_and_glides_to_it() {
        let mut core = core();
        core.selected.insert(2);

        assert!(core.pick_playing());
        assert_eq!(core.sorted_selection(), vec![5]);
        assert!(!core.select_due);
        assert_eq!(core.follow_cell, Some(5));

        // The glide waits for the grid's first layout, then lands on the tile's line.
        core.settle_follow(4);
        assert_eq!(core.glide_to, None);
        core.cross = px(600.);
        core.settle_follow(4);
        assert_eq!(core.glide_to, Some(1));
        assert_eq!(core.follow_cell, None);

        assert!(!core.pick_playing(), "nothing is due after the pick");
    }

    #[test]
    fn a_grid_opened_on_the_playing_tile_never_glides() {
        let mut core = core();
        core.glide_to = Some(3);
        core.open_on_playing();
        assert!(!core.pick_playing(), "the jump made the pick");

        core.settle_follow(4);
        assert_eq!(core.scroll.deferred_item_index(), None, "no layout yet");

        core.cross = px(600.);
        core.settle_follow(4);
        assert_eq!(core.scroll.deferred_item_index(), Some(1));
        assert_eq!(core.glide_to, None);

        // The next pick glides again.
        core.follow_cell = Some(9);
        core.settle_follow(4);
        assert_eq!(core.glide_to, Some(2));
    }

    #[test]
    fn hands_on_the_grid_selects_without_scrolling() {
        let mut core = core();
        core.handled_at = Some(Instant::now());

        assert!(core.pick_playing());
        assert_eq!(core.sorted_selection(), vec![5]);
        assert_eq!(core.follow_cell, None);

        let mut core = self::core();
        core.handled_at = Instant::now().checked_sub(HANDS_ON + Duration::from_millis(50));
        assert!(core.pick_playing());
        assert_eq!(core.follow_cell, Some(5));
    }

    #[test]
    fn nothing_playing_leaves_the_selection_alone() {
        let mut core = core();
        core.selected.insert(2);
        core.playing_key = None;
        core.playing_ix = None;

        assert!(!core.pick_playing());
        assert_eq!(core.sorted_selection(), vec![2]);
        assert!(!core.select_due);
    }

    #[test]
    fn a_pick_waits_for_the_library_to_place_the_track() {
        let mut core = core();
        core.playing_ix = None;

        assert!(!core.pick_playing());
        assert!(core.select_due, "the pick stays due");

        core.playing_ix = Some(3);
        assert!(core.pick_playing());
        assert_eq!(core.sorted_selection(), vec![3]);
    }

    #[test]
    fn the_users_own_touch_drops_a_waiting_pick() {
        let mut core = core();
        core.playing_ix = None;
        core.touch();

        assert!(!core.select_due);
        assert!(core.hands_on());
        core.playing_ix = Some(5);
        assert!(!core.pick_playing());
    }
}
