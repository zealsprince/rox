use std::collections::HashSet;
use std::time::Instant;

use gpui::{
    AnyElement, App, Div, Entity, EntityId, IntoElement, Modifiers, Pixels, ScrollStrategy,
    SharedString, WeakEntity, div, prelude::*, px,
};
use gpui_component::VirtualListScrollHandle;
use rox_dock::TabPanel;
use rox_library::cue::TrackKey;
use rox_library::order::{Kind, Order};
use rox_library::projection::{FilterSet, Projection, SortKey};

use crate::design::{palette, tokens};
use crate::panel::{self, AppState, FlickState, ResumeIdle, ScrubState};
use crate::player::Player;
use crate::query::search::SearchBox;

/// The runtime state the album, genre and artist grids share. None of it is persisted: each
/// panel's config keeps its own fields, since moving or renaming one would need a migration.
pub(crate) struct GridCore {
    /// The panel holding this core, for repaints from code that only has an `App`.
    pub(crate) entity: EntityId,
    pub(crate) letters: Vec<(SharedString, usize)>,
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
        self.scroll.scroll_to_item(line, strategy);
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

    pub(crate) fn play_ids(&mut self, ids: &[i64], state: &AppState, cx: &mut App) {
        let result = state.library.read(cx).keys_for(ids);
        match result {
            Ok(keys) => {
                self.error = None;
                state.player.update(cx, |player, cx| player.play(keys, cx));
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

    pub(crate) fn follow(&mut self, lanes: usize, cx: &mut App) {
        let Some(cell_ix) = self.playing_ix else {
            return;
        };

        self.letter_hold = None;
        self.glide_to = Some(cell_ix / lanes);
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

/// Adds the tile at `ix` to a rail's letters by its sort name. A tile with no name opens
/// the rail under "#" when it comes first, and anywhere else falls under the letter
/// before it.
pub(crate) fn push_letter(letters: &mut Vec<(SharedString, usize)>, name: &str, ix: usize) {
    if name.is_empty() && !letters.is_empty() {
        return;
    }

    let letter = panel::letter_initial(name);
    if letters.last().map(|(l, _)| l.as_ref()) != Some(letter.as_str()) {
        letters.push((SharedString::from(letter), ix));
    }
}

/// The rail over a wall of albums in `order`, `first_rows` being each tile's first row in
/// the order the tiles run. Only an order led by a name has a rail.
pub(crate) fn album_letters(
    projection: &Projection,
    order: &Order,
    first_rows: impl Iterator<Item = u32>,
) -> Vec<(SharedString, usize)> {
    let (column, table) = match order.leading(Kind::Album).map(|sort| sort.key) {
        Some(SortKey::AlbumArtist) => (&projection.album_artist, &projection.album_artists),

        Some(SortKey::Album) => (&projection.album, &projection.albums),

        _ => return Vec::new(),
    };

    let mut letters = Vec::new();
    for (ix, row) in first_rows.enumerate() {
        push_letter(
            &mut letters,
            table.sort_key(column[row as usize] as usize),
            ix,
        );
    }

    letters
}

/// Which rows a search and a filter leave, by row number. `None` when they leave them all.
pub(crate) fn hits(projection: &Projection, query: &str, filter: &FilterSet) -> Option<Vec<bool>> {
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
