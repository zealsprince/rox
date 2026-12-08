use std::collections::HashSet;
use std::time::Instant;

use gpui::{Pixels, SharedString, WeakEntity, px};
use gpui_component::VirtualListScrollHandle;
use rox_dock::TabPanel;
use rox_library::cue::TrackKey;

use crate::panel::{self, FlickState, ResumeIdle, ScrubState};

/// The runtime state the album, genre and artist grids share. None of it is persisted: each
/// panel's config keeps its own fields, since moving or renaming one would need a migration.
pub(crate) struct GridCore {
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
    pub(crate) fn new(restore: Option<usize>, selection_ids: Vec<i64>) -> Self {
        Self {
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
}
