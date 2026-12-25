//! The lists a heading on the strip can carry: the Pinned block, the playlists, albums and
//! artists the user pinned, and the Playlists block, every playlist in the library. Both draw
//! on a rail, each entry with its cover, and as covers alone when the rail is folded. A tab row
//! shows the heading without its list.
//!
//! A pin opens what it names in a view of the same Navigation that holds a fitting
//! panel: a playlist in a Playlists panel, an album or an artist selected in a grid or the library.

use std::path::PathBuf;
use std::sync::Arc;

use gpui::{
    AnyElement, App, Context, Div, Entity, ObjectFit, Pixels, SharedString, WeakEntity, Window,
    div, img, prelude::*, px, svg,
};
use gpui_component::Icon;
use gpui_component::menu::{ContextMenuExt as _, PopupMenu, PopupMenuItem};
use gpui_component::tooltip::Tooltip;
use rox_core::{QUEUE_CAP, settings};
use rox_design::assets::icons;
use rox_design::{palette, tokens};
use rox_dock::PanelView;
use rox_library::playlists::PlaylistKind;
use rox_panel_api::panel::{self, AppState};
use rox_panels::playlists::PlaylistsPanel;
use rox_services::catalog::{Library, LibraryEvent};
use rox_services::thumbs::Thumb;
use serde::de::DeserializeOwned;
use serde::{Deserialize, Deserializer, Serialize};

pub use rox_panel_api::pin::Pin;

use super::{CountSource, FOLDED_W, NavigationPanel, StripEntry, add_view_item, steer};
use crate::{composite, listen_play};

/// A pin or a playlist on an open rail: a cover beside a name over a small line.
const ROW_H: Pixels = px(44.);
const COVER: Pixels = px(32.);
const FOLDED_COVER: Pixels = px(28.);
/// A missing pin stays on the strip, faded, until it's removed.
const MISSING_OPACITY: f32 = 0.45;

/// Arrangements nest a few deep; this only stops a cycle from spinning.
pub(super) const DEEPEST: usize = 16;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Block {
    /// The user's pins, saved in the Navigation's `pins`.
    Pins,
    /// Every playlist in the library.
    Playlists,
}

impl Block {
    pub fn title(self) -> SharedString {
        match self {
            Block::Pins => rox_i18n::t!("navigation-block-pins"),
            Block::Playlists => rox_i18n::t!("navigation-block-playlists"),
        }
    }
}

/// What a heading's + makes.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum AddAction {
    Playlist,
}

impl AddAction {
    /// The opener the + runs.
    pub fn opener(self) -> fn(AppState, Vec<i64>, &mut App) {
        match self {
            AddAction::Playlist => rox_panel_api::openers::playlist_create,
        }
    }
}

/// A value this build can't read reads as none, so the heading that carries it stays.
pub fn lenient_option<'de, D: Deserializer<'de>, T: DeserializeOwned>(
    d: D,
) -> Result<Option<T>, D::Error> {
    let raw = Option::<serde_json::Value>::deserialize(d)?;
    Ok(raw.and_then(|value| serde_json::from_value(value).ok()))
}

/// The registry names of the panels a pin of this kind opens in, the likeliest first.
pub fn kinds(pin: &Pin) -> &'static [&'static str] {
    match pin {
        Pin::Playlist(_) => &["playlists"],
        Pin::Album { .. } => &["album grid", "library"],
        Pin::Artist(_) => &["artist grid"],
    }
}

/// What a view counts on the strip when it's the place for this kind of pin.
pub fn counted(pin: &Pin) -> CountSource {
    match pin {
        Pin::Playlist(_) => CountSource::Playlists,
        Pin::Album { .. } => CountSource::Albums,
        Pin::Artist(_) => CountSource::Artists,
    }
}

/// The view holding a panel of one of `kinds`, and the way down to it: the view, any
/// arrangements between, the panel last. Every view is tried for the first kind before any for
/// the next, the views in `first` before the rest.
pub fn holder(
    views: &[Arc<dyn PanelView>],
    first: &[usize],
    kinds: &[&str],
    cx: &App,
) -> Option<(usize, Vec<Arc<dyn PanelView>>)> {
    let mut order: Vec<usize> = Vec::new();
    for ix in first.iter().copied().chain(0..views.len()) {
        if ix < views.len() && !order.contains(&ix) {
            order.push(ix);
        }
    }

    kinds.iter().find_map(|kind| {
        order
            .iter()
            .find_map(|&ix| path_to(&views[ix], kind, 0, cx).map(|path| (ix, path)))
    })
}

fn path_to(
    panel: &Arc<dyn PanelView>,
    kind: &str,
    depth: usize,
    cx: &App,
) -> Option<Vec<Arc<dyn PanelView>>> {
    if panel.panel_name(cx) == kind {
        return Some(vec![panel.clone()]);
    }
    if depth >= DEEPEST {
        return None;
    }

    composite::hosted_children(panel, cx)?
        .into_iter()
        .flatten()
        .find_map(|child| {
            let mut path = path_to(&child, kind, depth + 1, cx)?;
            path.insert(0, panel.clone());
            Some(path)
        })
}

/// Opens or selects what `pin` names in `panel`. False when the panel doesn't show it.
fn open_in(panel: &Arc<dyn PanelView>, pin: &Pin, library: &Entity<Library>, cx: &mut App) -> bool {
    let view = panel.view();
    match pin {
        Pin::Playlist(id) => view
            .downcast::<PlaylistsPanel>()
            .is_ok_and(|panel| panel.update(cx, |panel, cx| panel.open_playlist(*id, cx))),

        Pin::Album { artist, title } => {
            if let Ok(grid) = view.clone().downcast::<rox_panels::grid::GridPanel>() {
                return grid.update(cx, |grid, cx| grid.reveal_album(artist, title, cx));
            }

            let ids = album_ids(library.read(cx), artist, title);
            view.downcast::<rox_panels::library::LibraryPanel>()
                .is_ok_and(|list| list.update(cx, |list, cx| list.reveal_tracks(&ids, cx)))
        }

        Pin::Artist(name) => view
            .downcast::<rox_panels::artist_grid::ArtistGridPanel>()
            .is_ok_and(|grid| grid.update(cx, |grid, cx| grid.reveal_artist(name, cx))),
    }
}

// ── What the blocks list ──

/// A pin as the strip draws it.
#[derive(Clone, Debug, PartialEq)]
pub struct Shown {
    pub pin: Pin,
    pub name: String,
    pub art: Option<PathBuf>,
    /// What it names is gone from the library. The pin stays, so a rescan or an undo can find it
    /// again, until the user removes it.
    pub missing: bool,
}

#[derive(Clone, Debug, PartialEq)]
pub struct PlaylistRow {
    pub id: i64,
    pub name: String,
    pub tracks: usize,
    pub art: Option<PathBuf>,
    /// A smart playlist whose rules read plays or when a track was last played.
    pub reads_listens: bool,
}

/// Each pin with what `find` says of it, its name and cover, or marked missing. None is
/// dropped.
pub fn show(
    pins: &[Pin],
    mut find: impl FnMut(&Pin) -> Option<(String, Option<PathBuf>)>,
) -> Vec<Shown> {
    pins.iter()
        .map(|pin| match find(pin) {
            Some((name, art)) => Shown {
                pin: pin.clone(),
                name,
                art,
                missing: false,
            },

            None => Shown {
                pin: pin.clone(),
                name: match pin {
                    Pin::Playlist(_) => rox_i18n::t!("navigation-pin-missing-playlist").to_string(),
                    Pin::Album { title, .. } => title.clone(),
                    Pin::Artist(name) => name.clone(),
                },
                art: None,
                missing: true,
            },
        })
        .collect()
}

pub fn playlist_rows(library: &Library) -> Vec<PlaylistRow> {
    library
        .playlists()
        .into_iter()
        .map(|playlist| {
            let ids = library.playlist_ids(playlist.id);
            let reads_listens = playlist.kind == PlaylistKind::Smart
                && library
                    .playlist_definition(playlist.id)
                    .is_some_and(|def| def.reads_listens());
            PlaylistRow {
                id: playlist.id,
                name: playlist.name,
                tracks: ids.len(),
                art: ids.first().and_then(|&id| cover_of(library, id)),
                reads_listens,
            }
        })
        .collect()
}

fn cover_of(library: &Library, id: i64) -> Option<PathBuf> {
    library.paths_for(&[id]).ok()?.pop()
}

/// The cover the grids would draw for `row`: its file's, unless the track carries no tags.
fn cover_at(library: &Library, row: u32) -> Option<PathBuf> {
    let projection = library.projection()?;
    if projection.resolve(row).untagged() {
        return None;
    }
    cover_of(library, projection.db_id[row as usize])
}

/// The tracks of a pinned album or artist. None for a playlist, which has a menu of its own in
/// its panel.
fn pin_ids(library: &Library, pin: &Pin) -> Vec<i64> {
    let mut ids = match pin {
        Pin::Album { artist, title } => album_ids(library, artist, title),

        Pin::Artist(name) => match library.projection() {
            Some(projection) => library
                .artist_rows(name)
                .into_iter()
                .map(|row| projection.db_id[row as usize])
                .collect(),
            None => Vec::new(),
        },

        Pin::Playlist(_) => Vec::new(),
    };
    ids.truncate(QUEUE_CAP);

    ids
}

fn album_ids(library: &Library, artist: &str, title: &str) -> Vec<i64> {
    let Some(projection) = library.projection() else {
        return Vec::new();
    };
    library
        .album_rows(artist, title)
        .into_iter()
        .map(|row| projection.db_id[row as usize])
        .collect()
}

fn find_in(
    library: &Library,
    playlists: &[PlaylistRow],
    pin: &Pin,
) -> Option<(String, Option<PathBuf>)> {
    match pin {
        Pin::Playlist(id) => playlists
            .iter()
            .find(|row| row.id == *id)
            .map(|row| (row.name.clone(), row.art.clone())),

        Pin::Album { artist, title } => {
            let &row = library.album_rows(artist, title).first()?;
            let art = cover_at(library, row);
            Some((title.clone(), art))
        }

        Pin::Artist(name) => {
            let rows = library.artist_rows(name);
            let projection = library.projection()?;
            let row = rows
                .iter()
                .copied()
                .find(|&row| !projection.resolve(row).album.is_empty())
                .or_else(|| rows.first().copied())?;
            Some((name.clone(), cover_at(library, row)))
        }
    }
}

/// What the blocks draw, read from the library once and kept until it changes.
#[derive(Default)]
pub struct Shelf {
    playlists: Option<Arc<Vec<PlaylistRow>>>,
    pins: Option<(Vec<Pin>, Arc<Vec<Shown>>)>,
}

impl Shelf {
    /// Drops what `event` could have changed. True when it dropped anything.
    pub fn on_library(&mut self, event: &LibraryEvent) -> bool {
        let stale = match event {
            LibraryEvent::PlaylistsChanged | LibraryEvent::Opened | LibraryEvent::Updated => true,

            LibraryEvent::Played | LibraryEvent::PlaysReloaded => self
                .playlists
                .as_ref()
                .is_some_and(|rows| rows.iter().any(|row| row.reads_listens)),

            _ => false,
        };
        if !stale {
            return false;
        }

        let held = self.playlists.is_some() || self.pins.is_some();
        self.playlists = None;
        self.pins = None;
        held
    }

    pub fn playlists(&mut self, library: &Library) -> Arc<Vec<PlaylistRow>> {
        self.playlists
            .get_or_insert_with(|| Arc::new(playlist_rows(library)))
            .clone()
    }

    pub fn pins(&mut self, pins: &[Pin], library: &Library) -> Arc<Vec<Shown>> {
        if let Some((made_for, shown)) = &self.pins
            && made_for == pins
        {
            return shown.clone();
        }

        let playlists = self.playlists(library);
        let shown = Arc::new(show(pins, |pin| find_in(library, &playlists, pin)));
        self.pins = Some((pins.to_vec(), shown.clone()));
        shown
    }
}

// ── Pin to Navigation ──

/// "Pin to Navigation" in a panel's item menu, for the window's last used Navigation with a
/// Pinned block. With none, the menu is unchanged.
pub fn pin_item(menu: PopupMenu, pin: Pin, window: &mut Window, cx: &mut App) -> PopupMenu {
    let Some(nav) = steer::pin_target(window, cx) else {
        return menu;
    };

    let pinned = nav.read(cx).deck.config.pins.contains(&pin);
    let weak = nav.downgrade();
    menu.item(
        PopupMenuItem::new(rox_i18n::t!("navigation-pin"))
            .icon(Icon::default().path(icons::PIN))
            .checked(pinned)
            .disabled(pinned)
            .on_click(move |_, _, cx| {
                if let Some(nav) = weak.upgrade() {
                    nav.update(cx, |nav, cx| nav.add_pin(pin.clone(), cx));
                }
            }),
    )
}

// ── Drawing ──

/// Which list an entry belongs to, for its id and its menu.
#[derive(Clone)]
enum Entry {
    Pin(usize, Shown),
    Playlist(PlaylistRow),
}

impl NavigationPanel {
    pub fn add_pin(&mut self, pin: Pin, cx: &mut Context<Self>) {
        self.edit(cx, |config| {
            config.pin(pin);
        });
    }

    pub fn unpin(&mut self, pin: &Pin, cx: &mut Context<Self>) {
        self.edit(cx, |config| {
            config.unpin(pin);
        });
    }

    fn move_pin(&mut self, at: usize, up: bool, cx: &mut Context<Self>) {
        self.edit(cx, |config| config.move_pin(at, up));
    }

    /// Shows the view holding a panel that fits `pin` and opens what it names there. False when
    /// no view holds one.
    pub fn open_pin(&mut self, pin: &Pin, window: &mut Window, cx: &mut Context<Self>) -> bool {
        // A view counting this kind on the strip is where the look lists it, so it goes before
        // the showing view, which may only hold a shelf of a few.
        let config = &self.deck.config;
        let first: Vec<usize> = config
            .views
            .iter()
            .position(|view| view.count == Some(counted(pin)))
            .into_iter()
            .chain([config.active])
            .collect();
        let Some((ix, path)) = holder(&self.deck.views, &first, kinds(pin), cx) else {
            return false;
        };

        self.go(ix, window, cx);
        for pair in path.windows(2) {
            composite::reveal(&pair[0], &pair[1], window, cx);
        }
        if let Some(panel) = path.last() {
            open_in(panel, pin, &self.state.library, cx);
        }
        true
    }

    /// Plays a playlist in the order the panel it opens in lists it.
    fn play_playlist(&self, id: i64, cx: &mut Context<Self>) {
        let panel = holder(&self.deck.views, &[], kinds(&Pin::Playlist(id)), cx)
            .and_then(|(_, path)| path.last()?.view().downcast::<PlaylistsPanel>().ok());

        match panel {
            Some(panel) => panel.update(cx, |panel, cx| panel.play_playlist(id, cx)),
            None => rox_panels::playlists::play_playlist(&self.state, id, cx),
        }
    }

    /// Whether any heading carries a block, so a library change has something to redraw.
    pub(super) fn blocks_shown(&self) -> bool {
        let config = &self.deck.config;
        config.edge.rail() && (config.has_block(Block::Pins) || config.has_block(Block::Playlists))
    }

    /// Whether `block` has nothing to list. A pin whose target is gone still counts.
    pub(super) fn block_is_empty(&mut self, block: Block, cx: &mut Context<Self>) -> bool {
        match block {
            Block::Pins => self.deck.config.pins.is_empty(),

            Block::Playlists => {
                let library = self.state.library.read(cx);
                self.shelf.playlists(library).is_empty()
            }
        }
    }

    /// The entries of `block`, drawn under its heading on a rail.
    pub(super) fn block(
        &mut self,
        block: Block,
        folded: bool,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let entries: Vec<Entry> = {
            let library = self.state.library.read(cx);
            match block {
                Block::Pins => {
                    let pins = self.deck.config.pins.clone();
                    self.shelf
                        .pins(&pins, library)
                        .iter()
                        .cloned()
                        .enumerate()
                        .map(|(at, shown)| Entry::Pin(at, shown))
                        .collect()
                }

                Block::Playlists => self
                    .shelf
                    .playlists(library)
                    .iter()
                    .cloned()
                    .map(Entry::Playlist)
                    .collect(),
            }
        };

        // An empty Pinned block says how to fill it, or its heading reads as broken.
        if block == Block::Pins && entries.is_empty() && !folded {
            return div()
                .px(tokens::SPACE_SM)
                .pb(tokens::SPACE_XS)
                .text_xs()
                .text_color(palette::text_dim())
                .child(rox_i18n::t!("navigation-pins-empty"))
                .into_any_element();
        }

        let rows: Vec<AnyElement> = entries
            .into_iter()
            .map(|entry| self.block_entry(entry, folded, cx))
            .collect();
        div()
            .flex()
            .flex_col()
            .gap(px(2.))
            .children(rows)
            .into_any_element()
    }

    fn block_entry(&mut self, entry: Entry, folded: bool, cx: &mut Context<Self>) -> AnyElement {
        let (id, name, line, art, round, fallback, missing) = match &entry {
            Entry::Pin(at, shown) => {
                let (kind, fallback, round) = match &shown.pin {
                    Pin::Playlist(_) => (
                        rox_i18n::t!("navigation-pin-playlist"),
                        icons::LIST_MUSIC,
                        false,
                    ),
                    Pin::Album { .. } => (rox_i18n::t!("navigation-pin-album"), icons::DISC, false),
                    Pin::Artist(_) => (rox_i18n::t!("navigation-pin-artist"), icons::USER, true),
                };
                let line = if shown.missing {
                    rox_i18n::t!("navigation-pin-missing")
                } else {
                    kind
                };
                (
                    gpui::ElementId::from(("navigation-pin", *at)),
                    shown.name.clone(),
                    line,
                    shown.art.clone(),
                    round,
                    fallback,
                    shown.missing,
                )
            }

            Entry::Playlist(row) => (
                gpui::ElementId::from(("navigation-playlist", row.id as usize)),
                row.name.clone(),
                rox_i18n::t!("settings-common-tracks-count", count = row.tracks as u64),
                row.art.clone(),
                false,
                icons::LIST_MUSIC,
                false,
            ),
        };
        let name = SharedString::from(name);
        let cover = self.cover(
            art,
            if folded { FOLDED_COVER } else { COVER },
            round,
            fallback,
            cx,
        );

        let weak = cx.entity().downgrade();
        let pin = match &entry {
            Entry::Pin(_, shown) => shown.pin.clone(),
            Entry::Playlist(row) => Pin::Playlist(row.id),
        };
        let open = pin.clone();
        let tip = if missing {
            SharedString::from(format!("{name}\n{line}"))
        } else {
            name.clone()
        };

        let body = div()
            .id(id)
            .relative()
            .flex_none()
            .h(if folded { FOLDED_W - px(8.) } else { ROW_H })
            .flex()
            .flex_row()
            .items_center()
            .gap(tokens::SPACE_SM)
            .map(|d| {
                if folded {
                    d.justify_center()
                } else {
                    d.px(tokens::SPACE_XS)
                }
            })
            .rounded(tokens::RADIUS)
            .text_color(palette::text())
            .when(!missing, |d| {
                d.cursor_pointer()
                    .hover(|d| d.bg(palette::bg_control_hover()))
                    .on_click(move |event, window, cx| {
                        let Some(this) = weak.upgrade() else {
                            return;
                        };

                        // The first of the two clicks has opened it.
                        this.update(cx, |this, cx| match (&open, event.click_count()) {
                            (Pin::Playlist(id), 2) => this.play_playlist(*id, cx),
                            (Pin::Playlist(_), 3..) => {}
                            _ => {
                                this.open_pin(&open, window, cx);
                            }
                        });
                    })
            })
            .child(
                div()
                    .when(missing, |d| d.opacity(MISSING_OPACITY))
                    .child(cover),
            )
            .when(!folded, |d| {
                d.child(
                    div()
                        .flex_1()
                        .min_w_0()
                        .flex()
                        .flex_col()
                        .when(missing, |d| d.opacity(MISSING_OPACITY))
                        .child(div().text_sm().truncate().child(name.clone()))
                        .child(
                            div()
                                .text_xs()
                                .text_color(palette::text_muted())
                                .truncate()
                                .child(line.clone()),
                        ),
                )
            })
            .when(missing && !folded, |d| {
                let pin = pin.clone();
                let weak = cx.entity().downgrade();
                d.child(
                    div()
                        .id("navigation-pin-remove")
                        .flex_none()
                        .size(px(20.))
                        .flex()
                        .items_center()
                        .justify_center()
                        .rounded(tokens::RADIUS)
                        .cursor_pointer()
                        .hover(|d| d.bg(palette::bg_control_hover()))
                        .tooltip(|window, cx| {
                            Tooltip::new(rox_i18n::t!("navigation-unpin")).build(window, cx)
                        })
                        .on_click(move |_, _, cx| {
                            cx.stop_propagation();
                            if let Some(this) = weak.upgrade() {
                                this.update(cx, |this, cx| this.unpin(&pin, cx));
                            }
                        })
                        .child(
                            svg()
                                .path(icons::CLOSE)
                                .size(px(12.))
                                .text_color(palette::text_muted()),
                        ),
                )
            })
            .when(folded || missing, |d| {
                d.tooltip(move |window, cx| Tooltip::new(tip.clone()).build(window, cx))
            });

        match entry {
            Entry::Pin(at, shown) => self.pin_menu(at, shown, body, cx),
            Entry::Playlist(_) => body.into_any_element(),
        }
    }

    /// A pin's own menu, outside design mode too: the track actions of an album or artist, Unpin,
    /// and Add View and the moves in design mode.
    fn pin_menu(
        &self,
        at: usize,
        shown: Shown,
        body: impl IntoElement + ParentElement + Styled + 'static,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let weak = cx.entity().downgrade();
        let count = self.deck.config.pins.len();
        let heading = self.deck.config.strip.iter().position(|entry| {
            matches!(
                entry,
                StripEntry::Heading {
                    block: Some(Block::Pins),
                    ..
                }
            )
        });
        let state = self.state.clone();
        let workspace = self.workspace.clone();
        let host = cx.entity_id();
        div()
            .id(("navigation-pin-menu", at))
            .flex_none()
            .child(body.context_menu(move |menu, window, cx| {
                let add = settings::design_mode().then(|| {
                    add_view_item(
                        weak.clone(),
                        state.clone(),
                        workspace.clone(),
                        host,
                        heading,
                        window,
                        cx,
                    )
                });

                let menu = pin_heading(menu, &shown, add);
                let menu = pin_actions(menu, &state, &shown, window, cx);
                pin_menu(menu, weak.clone(), at, count, &shown)
            }))
            .into_any_element()
    }

    /// The cover the grids draw, from the same thumbnails, or `fallback` while there's none.
    fn cover(
        &mut self,
        art: Option<PathBuf>,
        side: Pixels,
        round: bool,
        fallback: &'static str,
        cx: &mut Context<Self>,
    ) -> Div {
        let thumb = match art {
            Some(path) => self
                .state
                .thumbs
                .update(cx, |thumbs, cx| thumbs.get(&path, cx)),
            None => Thumb::Missing,
        };
        let radius = if round { side / 2. } else { tokens::RADIUS };

        let frame = div()
            .flex_none()
            .size(side)
            .overflow_hidden()
            .rounded(radius)
            .bg(palette::bg_elevated());
        match thumb {
            Thumb::Ready(image) => frame.child(
                img(image)
                    .size_full()
                    .object_fit(ObjectFit::Cover)
                    .rounded(radius),
            ),

            Thumb::Pending | Thumb::Missing => frame.flex().items_center().justify_center().child(
                svg()
                    .path(fallback)
                    .size(side * 0.5)
                    .text_color(palette::text_faint()),
            ),
        }
    }

    /// The + beside a heading on an open rail.
    pub(super) fn add_button(&self, at: usize, action: AddAction) -> impl IntoElement {
        let state = self.state.clone();
        div()
            .id(("navigation-heading-add", at))
            .flex_none()
            .size(px(20.))
            .flex()
            .items_center()
            .justify_center()
            .rounded(tokens::RADIUS)
            .children(rox_panel_kit::ui::control_edge(tokens::RADIUS))
            .cursor_pointer()
            .hover(|d| d.bg(palette::bg_control_hover()))
            .tooltip(move |window, cx| Tooltip::new(add_tip(action)).build(window, cx))
            .on_click(move |_, _, cx| {
                cx.stop_propagation();
                (action.opener())(state.clone(), Vec::new(), cx);
            })
            .child(
                svg()
                    .path(icons::PLUS)
                    .size(px(14.))
                    .text_color(palette::text_muted()),
            )
    }
}

fn add_tip(action: AddAction) -> SharedString {
    match action {
        AddAction::Playlist => rox_i18n::t!("playlists-new"),
    }
}

fn pin_heading(menu: PopupMenu, shown: &Shown, add: Option<PopupMenuItem>) -> PopupMenu {
    let menu = menu.label(SharedString::from(shown.name.clone()));

    match add {
        Some(add) => menu.item(add).separator(),
        None => menu,
    }
}

/// The track actions of a pinned album or artist, none for a playlist or a missing pin.
fn pin_actions(
    menu: PopupMenu,
    state: &AppState,
    shown: &Shown,
    window: &mut Window,
    cx: &mut App,
) -> PopupMenu {
    let ids = pin_ids(state.library.read(cx), &shown.pin);
    if ids.is_empty() {
        return menu;
    }

    let extras = panel::Extras {
        artist: match &shown.pin {
            Pin::Artist(name) => Some(name.clone()),
            _ => None,
        },
        ..panel::Extras::default()
    };
    let (play_state, played, name) = (state.clone(), ids.clone(), shown.name.clone());

    panel::track_actions_with(
        menu,
        state.clone(),
        ids,
        rox_i18n::t!("library-play"),
        extras,
        window,
        cx,
        move |_, cx| listen_play::play_whole(&play_state, &played, &name, cx),
    )
    .separator()
}

fn pin_menu(
    menu: PopupMenu,
    weak: WeakEntity<NavigationPanel>,
    at: usize,
    count: usize,
    shown: &Shown,
) -> PopupMenu {
    let pin = shown.pin.clone();
    let unpin = weak.clone();
    let menu = menu.item(
        PopupMenuItem::new(rox_i18n::t!("navigation-unpin"))
            .icon(Icon::default().path(icons::PIN_OFF))
            .on_click(move |_, _, cx| {
                if let Some(this) = unpin.upgrade() {
                    this.update(cx, |this, cx| this.unpin(&pin, cx));
                }
            }),
    );
    if !settings::design_mode() {
        return menu;
    }

    let up = weak.clone();
    let down = weak;
    menu.separator()
        .item(
            PopupMenuItem::new(rox_i18n::t!("navigation-entry-move-up"))
                .icon(Icon::default().path(icons::ARROW_UP))
                .disabled(at == 0)
                .on_click(move |_, _, cx| {
                    if let Some(this) = up.upgrade() {
                        this.update(cx, |this, cx| this.move_pin(at, true, cx));
                    }
                }),
        )
        .item(
            PopupMenuItem::new(rox_i18n::t!("navigation-entry-move-down"))
                .icon(Icon::default().path(icons::ARROW_DOWN))
                .disabled(at + 1 >= count)
                .on_click(move |_, _, cx| {
                    if let Some(this) = down.upgrade() {
                        this.update(cx, |this, cx| this.move_pin(at, false, cx));
                    }
                }),
        )
}

#[cfg(test)]
mod tests {
    use std::cell::RefCell;
    use std::rc::Rc;

    use gpui::TestAppContext;
    use rox_core::settings::Settings;
    use rox_library::store;

    use super::*;

    #[test]
    fn a_missing_pin_is_kept_and_marked() {
        let pins = [
            Pin::Playlist(4),
            Pin::Album {
                artist: "Claude Debussy".into(),
                title: "Suite bergamasque".into(),
            },
            Pin::Artist("Erik Satie".into()),
        ];
        let shown = show(&pins, |pin| match pin {
            Pin::Playlist(_) => Some(("Quiet Hours".into(), None)),
            Pin::Album { .. } => None,
            Pin::Artist(name) => Some((name.clone(), Some(PathBuf::from("/a.flac")))),
        });

        assert_eq!(shown.len(), 3, "a missing pin isn't dropped");
        assert!(!shown[0].missing && !shown[2].missing);
        assert!(shown[1].missing);
        assert_eq!(
            shown[1].name, "Suite bergamasque",
            "it keeps the name it was pinned by"
        );
        assert_eq!(shown[1].pin, pins[1]);
        assert_eq!(
            shown[2].art.as_deref(),
            Some(std::path::Path::new("/a.flac"))
        );
    }

    #[gpui::test]
    fn a_pinned_album_or_artist_acts_on_its_own_tracks(cx: &mut TestAppContext) {
        let tmp = tempfile::tempdir().unwrap();
        let db = tmp.path().join("library.db");
        let mut conn = store::open(&db).unwrap();
        store::init_schema(&conn).unwrap();
        let track = |path: &str, artist: &str, album: &str| rox_library::TrackRow {
            path: path.into(),
            title: path.into(),
            artist: artist.into(),
            album_artist: artist.into(),
            album: album.into(),
            ..Default::default()
        };
        let rows = [
            track("/m/1.flac", "Satie", "Gymnopedies"),
            track("/m/2.flac", "Satie", "Gnossiennes"),
            track("/m/3.flac", "Debussy", "Images"),
        ];
        store::insert_batch(&mut conn, &rows).unwrap();

        // With the watch on, a library that opens with tracks scans their folder and writes the
        // time of it to the settings in the data home.
        let mut settings = Settings::default();
        settings.watch_library = false;
        let library = cx.new(|cx| Library::at(db.clone(), settings, cx));
        cx.run_until_parked();

        library.read_with(cx, |library, _| {
            let titles = |pin: Pin| {
                let mut titles: Vec<String> = pin_ids(library, &pin)
                    .iter()
                    .filter_map(|&id| library.paths_for(&[id]).ok()?.pop())
                    .map(|path| path.display().to_string())
                    .collect();
                titles.sort();
                titles
            };

            let album = Pin::Album {
                artist: "Satie".into(),
                title: "Gnossiennes".into(),
            };
            assert_eq!(titles(album), ["/m/2.flac"]);
            assert_eq!(
                titles(Pin::Artist("Satie".into())),
                ["/m/1.flac", "/m/2.flac"]
            );
            assert!(titles(Pin::Artist("Nobody".into())).is_empty());
            assert!(titles(Pin::Playlist(1)).is_empty());
        });
    }

    #[test]
    fn the_heading_plus_runs_the_new_playlist_opener() {
        let create: fn(AppState, Vec<i64>, &mut App) = rox_panel_api::openers::playlist_create;
        assert!(std::ptr::fn_addr_eq(AddAction::Playlist.opener(), create));
    }

    #[gpui::test]
    fn the_playlists_block_follows_playlist_changes(cx: &mut TestAppContext) {
        let tmp = tempfile::tempdir().unwrap();
        let db = tmp.path().join("library.db");
        store::init_schema(&store::open(&db).unwrap()).unwrap();
        let library = cx.new(|cx| Library::at(db.clone(), Settings::default(), cx));
        cx.run_until_parked();

        let shelf = Rc::new(RefCell::new(Shelf::default()));
        let names = |cx: &mut TestAppContext| -> Vec<String> {
            library.read_with(cx, |library, _| {
                shelf
                    .borrow_mut()
                    .playlists(library)
                    .iter()
                    .map(|row| row.name.clone())
                    .collect()
            })
        };
        let before = names(cx);

        let heard = shelf.clone();
        let _subscription = cx.update(|cx| {
            cx.subscribe(&library, move |_, event: &LibraryEvent, _| {
                heard.borrow_mut().on_library(event);
            })
        });
        let id = library
            .update(cx, |library, cx| library.create_playlist("Quiet Hours", cx))
            .expect("a playlist");
        cx.run_until_parked();

        let after = names(cx);
        assert_eq!(after.len(), before.len() + 1);
        assert!(after.contains(&"Quiet Hours".to_string()));

        library.update(cx, |library, cx| library.delete_playlist(id, cx));
        cx.run_until_parked();
        assert_eq!(names(cx), before, "a deleted playlist leaves the block");
    }

    #[gpui::test]
    fn a_play_makes_the_block_stale_only_with_a_playlist_that_reads_plays(cx: &mut TestAppContext) {
        let tmp = tempfile::tempdir().unwrap();
        let db = tmp.path().join("library.db");
        store::init_schema(&store::open(&db).unwrap()).unwrap();
        let library = cx.new(|cx| Library::at(db.clone(), Settings::default(), cx));
        cx.run_until_parked();

        let add = |name: &str, query: &str, cx: &mut TestAppContext| {
            let def = rox_library::playlists::SmartDef {
                query: query.to_string(),
                ..Default::default()
            };
            library.update(cx, |library, cx| {
                library.create_smart_playlist(name, &def, None, cx)
            });
        };
        let stale = |cx: &mut TestAppContext| {
            library.read_with(cx, |library, _| {
                let mut shelf = Shelf::default();
                shelf.playlists(library);
                shelf.on_library(&LibraryEvent::Played)
            })
        };

        add("Loud", "genre:metal", cx);
        assert!(!stale(cx));

        add("Unplayed", "plays:0", cx);
        assert!(stale(cx));
    }
}
