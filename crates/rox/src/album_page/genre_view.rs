//! Draws a genre's page. All of it scrolls as one, and only the wall's lines on screen are laid
//! out: a large genre has over a hundred of them.

use std::cell::Cell;
use std::ops::Range;
use std::rc::Rc;

use gpui::{
    Bounds, ClickEvent, Context, Div, DragMoveEvent, ElementId, EntityId, FocusHandle,
    KeyDownEvent, MouseButton, MouseDownEvent, MouseMoveEvent, MouseUpEvent, Pixels, ScrollHandle,
    SharedString, Stateful, Window, canvas, div, fill, point, prelude::*, px, size,
};
use gpui_component::menu::ContextMenuExt as _;
use gpui_component::scroll::Scrollbar;

use rox_core::QUEUE_CAP;
use rox_design::assets::icons;
use rox_design::{palette, tokens};
use rox_i18n::format::format_int;
use rox_panel_api::group_head::{self, ArtSide, TileFace};
use rox_panel_api::panel;
use rox_panel_kit::ui;
use rox_services::thumbs::Thumb;
use rox_services::whole_pick;

use super::genre::{Artist, Genre, Narrow};
use super::{AlbumPage, Body, PageEvent, Subject, WALL_PAD, ids_of, tile_height, wall};
use crate::power_search::Seed;

/// How many artists show at first, and how many more each Show More brings.
const ARTISTS: usize = 8;
const ARTISTS_MORE: usize = 40;

const CHART_H: f32 = 64.;
/// The widest a year's bar gets, for a genre with a few years.
const BAR_MAX: f32 = 48.;

const COVERS: usize = 4;

/// Lines of the wall laid out past each edge of the view.
const SPARE_LINES: usize = 1;

/// Where the page was scrolled to and what was being done on it.
#[derive(Default)]
pub(super) struct GenreView {
    scroll: ScrollHandle,
    wall: Rc<Cell<Option<Wall>>>,
    /// Artists shown past the first few.
    more: usize,
    chart: Rc<Cell<Bounds<Pixels>>>,
    /// The bar the keys are on, and the one under the pointer.
    at: Option<usize>,
    hovered: Option<usize>,
    /// The bar a range starts from.
    anchor: Option<usize>,
    /// Letting go clears the years: the press was on the one that's picked.
    clears: bool,
    /// The control Tab last landed on.
    focused: Option<FocusHandle>,
}

/// The wall as last laid out: how far down the page it starts, and the height of a line.
#[derive(Clone, Copy, PartialEq)]
struct Wall {
    top: Pixels,
    line: Pixels,
}

impl GenreView {
    /// The lines of the wall in view and a few around them.
    fn lines(&self, count: usize, line: Pixels) -> Range<usize> {
        let room = self.scroll.bounds().size.height;
        let Some(wall) = self.wall.get().filter(|_| room > px(0.)) else {
            return 0..count.min(4);
        };

        let from = -self.scroll.offset().y - wall.top;
        let first = (from / line).floor().max(0.) as usize;
        let last = ((from + room) / line).ceil().max(0.) as usize;

        first.saturating_sub(SPARE_LINES).min(count)..(last + SPARE_LINES).min(count)
    }

    /// Scrolls just far enough to have a line of the wall in view.
    pub(super) fn show_line(&self, line: usize) {
        let Some(wall) = self.wall.get() else {
            return;
        };
        let room = self.scroll.bounds().size.height;
        let top = wall.top + wall.line * line as f32;

        let mut offset = self.scroll.offset();
        offset.y = offset.y.min(room - top - wall.line).max(-top).min(px(0.));
        self.scroll.set_offset(offset);
    }
}

/// A range of years on its way across the chart. It names its page, since two windows can have
/// one.
struct YearDrag(EntityId);

/// The width of each of `count` bars.
fn bar_step(width: f32, count: usize) -> f32 {
    (width / count.max(1) as f32).min(BAR_MAX)
}

/// The bar at `x` from the chart's left edge, `None` past the last one.
fn bar_at(x: f32, width: f32, count: usize) -> Option<usize> {
    let step = bar_step(width, count);
    let at = (step > 0. && x >= 0.).then(|| (x / step) as usize)?;

    (at < count).then_some(at)
}

fn years_text((first, last): (u16, u16)) -> SharedString {
    match first == last {
        true => first.to_string().into(),
        false => rox_i18n::t!(
            "genre-page-years",
            from = first.to_string(),
            to = last.to_string()
        ),
    }
}

/// What the page is narrowed down to, for the line under its name.
pub(super) fn narrowed(genre: &Genre) -> Option<String> {
    let artist = genre.narrow.artist.clone().map(SharedString::from);
    let years = genre.narrow.years.map(years_text);
    let parts: Vec<SharedString> = artist.into_iter().chain(years).collect();

    (!parts.is_empty()).then(|| parts.join(", "))
}

/// What the header counts besides the tracks.
pub(super) fn facts(genre: &Genre) -> impl Iterator<Item = String> + use<> {
    let (albums, artists) = (genre.album_count as u64, genre.artist_count as u64);

    [
        (albums > 0).then(|| rox_i18n::t!("status-count-albums", count = albums).to_string()),
        (artists > 0).then(|| rox_i18n::t!("status-count-artists", count = artists).to_string()),
    ]
    .into_iter()
    .flatten()
}

fn section() -> Div {
    div()
        .px(px(WALL_PAD))
        .pb(tokens::SPACE_MD)
        .flex()
        .flex_col()
        .gap(tokens::SPACE_SM)
}

/// A section's name, with what acts on it at the other end.
fn heading(name: SharedString) -> Div {
    div()
        .flex()
        .flex_row()
        .flex_wrap()
        .items_center()
        .gap(tokens::SPACE_SM)
        .child(
            div()
                .flex_1()
                .font_weight(gpui::FontWeight::SEMIBOLD)
                .child(name),
        )
}

impl AlbumPage {
    fn genre(&self) -> Option<&Genre> {
        match &self.page.as_ref()?.body {
            Body::Genre(genre) => Some(genre),
            _ => None,
        }
    }

    // ── Narrowing ──

    fn narrow_to(&mut self, narrow: Narrow, cx: &mut Context<Self>) {
        if narrow == self.narrow {
            return;
        }

        let library = self.state.library.read(cx);
        let (Some(projection), Some(genre)) = (library.projection(), self.genre()) else {
            return;
        };
        let page = genre.narrowed(projection, narrow);

        self.held = ids_of(projection, &page.rows);
        if let Body::Genre(genre) = &page.body {
            self.narrow = genre.narrow.clone();
        }
        self.page = Some(page);
        self.cursor = None;
        cx.notify();
    }

    /// Picks the years from one bar to another. A stretch with no tracks in it changes nothing.
    fn pick_years(&mut self, from: usize, to: usize, cx: &mut Context<Self>) {
        let Some(genre) = self.genre() else {
            return;
        };
        let any = genre.years[from.min(to)..=from.max(to)]
            .iter()
            .any(|&(_, tracks)| tracks > 0);
        let Some(years) = genre.stretch(from, to).filter(|_| any) else {
            return;
        };

        let narrow = Narrow {
            years: Some(years),
            ..self.narrow.clone()
        };
        self.narrow_to(narrow, cx);
    }

    fn all_years(&mut self, cx: &mut Context<Self>) {
        let narrow = Narrow {
            years: None,
            ..self.narrow.clone()
        };
        self.narrow_to(narrow, cx);
    }

    fn toggle_artist(&mut self, name: &str, cx: &mut Context<Self>) {
        let picked = self.narrow.artist.as_deref() == Some(name);
        let narrow = Narrow {
            artist: (!picked).then(|| name.to_string()),
            ..self.narrow.clone()
        };
        self.narrow_to(narrow, cx);
    }

    // ── Playing ──

    /// The names of Play and Add to Queue. A narrowed page says how much it plays, and one with
    /// more than a queue's worth says how much it adds.
    pub(super) fn action_labels(&self) -> (SharedString, SharedString) {
        let tracks = match self.genre() {
            Some(_) => self.held.len(),
            None => 0,
        };
        let counted = self.narrow.any() && (2..=QUEUE_CAP).contains(&tracks);

        (
            match counted {
                true => rox_i18n::t!("library-play-tracks", count = tracks as u64),
                false => rox_i18n::t!("library-play"),
            },
            match tracks > QUEUE_CAP {
                true => rox_i18n::t!(
                    "genre-page-queue-some",
                    count = format_int(QUEUE_CAP as i64),
                    total = format_int(tracks as i64)
                ),
                false => rox_i18n::t!("panel-add-to-queue"),
            },
        )
    }

    pub(super) fn queue_all(&mut self, cx: &mut Context<Self>) {
        let ids = match &self.page {
            Some(page) if matches!(page.body, Body::Genre(_)) => {
                panel::genre_ids(&self.state, &page.rows, cx)
            }
            _ => self.all_ids(),
        };

        panel::queue_tracks(&self.state, &ids, false, cx);
    }

    /// Plays what's shown from the oldest year to the newest, shuffle on or not.
    fn play_through_years(&mut self, cx: &mut Context<Self>) {
        let ids = {
            let library = self.state.library.read(cx);
            let (Some(projection), Some(page)) = (library.projection(), &self.page) else {
                return;
            };

            ids_of(
                projection,
                &whole_pick::through_years(projection, &page.rows, QUEUE_CAP),
            )
        };
        let Some(keys) = self.keys(&ids, cx) else {
            return;
        };

        let name = self.subject.name().to_string();
        self.state.player.update(cx, |player, cx| {
            player.play_in_order(keys, cx);
            player.set_played_from(name);
        });
        cx.emit(PageEvent::Picked);
    }

    /// Opens Power Search on the tracks shown: as a search where one finds just those, and as
    /// the tracks themselves where none does.
    fn open_power_search(&mut self, cx: &mut Context<Self>) {
        let (Some(page), Some(genre)) = (&self.page, self.genre()) else {
            return;
        };
        let library = self.state.library.read(cx);
        let Some(projection) = library.projection() else {
            return;
        };

        let mut shown = page.rows.clone();
        shown.sort_unstable();
        let query = genre.queries().into_iter().find(|query| {
            let mut found = projection.search(query);
            found.sort_unstable();
            found == shown
        });
        let seed = Seed {
            ids: self.held.clone(),
            label: [genre.name().to_string()]
                .into_iter()
                .chain(narrowed(genre))
                .collect::<Vec<_>>()
                .join(", ")
                .into(),
        };

        // The page can be in the search window itself, which can't change under its own click.
        let state = self.state.clone();
        cx.defer(move |cx| match query {
            Some(query) => crate::search_window::open_with_query(state, &query, cx),
            None => crate::search_window::open_seeded(state, seed, cx),
        });
        cx.emit(PageEvent::Taken);
    }

    // ── Drawing ──

    /// The covers of the first albums, or the genre's own colors when none has one.
    pub(super) fn collage(&mut self, side: Pixels, cx: &mut Context<Self>) -> Div {
        let first: Vec<i64> = self
            .genre()
            .into_iter()
            .flat_map(|genre| &genre.tiles)
            .filter(|tile| !tile.title.text.is_empty())
            .filter_map(|tile| self.held.get(tile.rows.start).copied())
            .take(2 * COVERS)
            .collect();
        let covers: Vec<Thumb> = first
            .into_iter()
            .map(|id| self.cover(id, cx))
            .filter(|cover| !matches!(cover, Thumb::Missing))
            .take(COVERS)
            .collect();
        let face = match covers.is_empty() {
            true => TileFace::Gradient,
            false => TileFace::Mosaic,
        };

        div()
            .flex_none()
            .relative()
            .size(side)
            .child(group_head::genre_tile(
                face,
                &covers,
                self.subject.name(),
                side,
                tokens::RADIUS.into(),
                px(0.),
                ArtSide::Left,
                px(0.),
            ))
    }

    /// Stands in for the page of a genre no track has.
    pub(super) fn genre_missing(&self, cx: &mut Context<Self>) -> Div {
        div()
            .flex_1()
            .min_w_0()
            .p(px(WALL_PAD))
            .flex()
            .flex_col()
            .items_center()
            .justify_center()
            .gap(tokens::SPACE_XS)
            .text_center()
            .child(
                div()
                    .max_w_full()
                    .line_clamp(3)
                    .child(self.subject.name().to_string()),
            )
            .child(
                div()
                    .text_color(palette::text_muted())
                    .child(rox_i18n::t!("genre-page-empty")),
            )
            .child(
                div().pt(tokens::SPACE_SM).child(
                    ui::small_button(
                        rox_i18n::t!("tag-genres-heading"),
                        icons::TAG,
                        false,
                        cx.listener(|this, _, _, cx| {
                            crate::genre_tagger::open(this.state.clone(), cx)
                        }),
                    )
                    .keyed("genre-page-tag"),
                ),
            )
    }

    pub(super) fn genre_body(&mut self, window: &mut Window, cx: &mut Context<Self>) -> Div {
        let header = self.header_with_menu(window, cx);
        let years = self.years_section(window, cx);
        let artists = self.artists_section(window, cx);
        let [albums, wall] = self.albums_section(window, cx);
        let related = self.related_section(window, cx);

        let at = window.focused(cx).filter(|_| ui::focus_visible(cx));
        let moved = at != self.genre.focused;
        self.genre.focused = at;

        let above = [
            Some(div().child(header)),
            years,
            artists,
            related,
            Some(albums),
        ];
        let above: Vec<Div> = above
            .into_iter()
            .flatten()
            .enumerate()
            .map(|(ix, part)| self.followed(ix, part, moved, window, cx))
            .collect();

        div()
            .relative()
            .min_h_0()
            .flex()
            .flex_col()
            .when(!self.modal, |d| d.flex_1())
            .child(
                div()
                    .id("genre-page")
                    .min_h_0()
                    .when(!self.modal, |d| d.flex_1())
                    .overflow_y_scroll()
                    .track_scroll(&self.genre.scroll)
                    .children(above)
                    .child(wall),
            )
            .child(
                div()
                    .absolute()
                    .inset_0()
                    .child(Scrollbar::vertical(&self.genre.scroll)),
            )
    }

    /// The part of the page at `ix`, brought into view when Tab has `moved` into it. The wall
    /// follows its own cursor.
    fn followed(
        &self,
        ix: usize,
        part: Div,
        moved: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Div {
        let focus = ui::control_focus(("genre-page-part", ix), window, cx);

        let scroll = &self.genre.scroll;
        let fits = scroll
            .bounds_for_item(ix)
            .is_some_and(|part| part.size.height <= scroll.bounds().size.height);
        if moved && fits && focus.contains_focused(window, cx) {
            scroll.scroll_to_item(ix);
        }

        // The handle only tells what's inside it: a press on the part must not take the focus
        // from the wall.
        div()
            .track_focus(&focus)
            .on_any_mouse_down(|_, window, _| window.prevent_default())
            .child(part)
    }

    fn years_section(&mut self, window: &mut Window, cx: &mut Context<Self>) -> Option<Div> {
        let genre = self.genre()?;
        let undated = genre.undated as u64;
        let years = genre.years.clone();
        if years.is_empty() && undated == 0 {
            return None;
        }

        let picked = self.narrow.years;
        let playable = years
            .iter()
            .filter(|&&(year, tracks)| {
                tracks > 0 && picked.is_none_or(|(first, last)| (first..=last).contains(&year))
            })
            .count();
        let note = (undated > 0).then(|| {
            div()
                .text_xs()
                .text_color(palette::text_muted())
                .child(rox_i18n::t!("genre-page-undated", count = undated))
        });

        let head = heading(rox_i18n::t!("order-kind-years"))
            .when(picked.is_some(), |d| {
                d.child(
                    ui::small_button(
                        rox_i18n::t!("genre-page-years-all"),
                        icons::CLOSE,
                        false,
                        cx.listener(|this, _, _, cx| this.all_years(cx)),
                    )
                    .keyed("genre-page-years-all"),
                )
            })
            .when(playable > 1, |d| {
                d.child(
                    ui::small_button(
                        rox_i18n::t!("genre-page-through-years"),
                        icons::HISTORY,
                        false,
                        cx.listener(|this, _, _, cx| this.play_through_years(cx)),
                    )
                    .keyed("genre-page-through-years"),
                )
            });

        Some(
            section()
                .child(head)
                .when(!years.is_empty(), |d| {
                    d.child(self.chart(years, window, cx))
                })
                .children(note),
        )
    }

    /// A bar for each year, with the year under the pointer or the keys named below them.
    fn chart(
        &mut self,
        years: Vec<(u16, usize)>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Div {
        let count = years.len();
        let focus = ui::control_focus("genre-page-chart", window, cx);
        let focused = focus.is_focused(window);
        let picked = self.narrow.years;
        let lit = self
            .genre
            .hovered
            .or(self.genre.at.filter(|_| focused && ui::focus_visible(cx)))
            .filter(|&ix| ix < count);

        let said = match (lit, picked) {
            (Some(ix), _) => {
                let (year, tracks) = years[ix];
                let tracks = rox_i18n::t!("status-count-tracks", count = tracks as u64);
                format!("{year}, {tracks}").into()
            }
            (None, Some(picked)) => years_text(picked),
            (None, None) => SharedString::default(),
        };
        let (first, last) = (years[0].0, years[count - 1].0);
        let ends = div()
            .flex()
            .flex_row()
            .justify_between()
            .gap(tokens::SPACE_SM)
            .text_xs()
            .text_color(palette::text_muted())
            .child(first.to_string())
            .child(div().text_color(palette::text()).child(said))
            .child(match first == last {
                true => String::new(),
                false => last.to_string(),
            });

        let bounds = self.genre.chart.clone();
        let bars = canvas(
            |_, _, _| {},
            move |at, _, window, _| {
                bounds.set(at);
                paint_years(&years, picked, lit, at, window);
            },
        )
        .size_full();

        div()
            .flex()
            .flex_col()
            .gap(tokens::SPACE_XS)
            .child(
                div()
                    .id("genre-page-chart")
                    .relative()
                    .w_full()
                    .h(palette::scaled_px(CHART_H))
                    .cursor_pointer()
                    .key_context(
                        format!(
                            "{} {}",
                            rox_panel_kit::PANEL_NAV_CONTEXT,
                            ui::CONTROL_CONTEXT
                        )
                        .as_str(),
                    )
                    .track_focus(&focus.tab_index(0).tab_stop(true))
                    .on_mouse_down(MouseButton::Left, cx.listener(Self::press_year))
                    .on_mouse_up(
                        MouseButton::Left,
                        cx.listener(|this, _: &MouseUpEvent, _, cx| {
                            if std::mem::take(&mut this.genre.clears) {
                                this.all_years(cx);
                            }
                        }),
                    )
                    .on_mouse_move(cx.listener(move |this, event: &MouseMoveEvent, _, cx| {
                        // A drag names the bar it's on, and gpui reports no leaving after one.
                        let at = match event.pressed_button {
                            Some(_) => None,
                            None => this.year_under(event.position.x, count),
                        };
                        this.hover_year(at, cx);
                    }))
                    .on_hover(cx.listener(|this, over: &bool, _, cx| {
                        if !over {
                            this.hover_year(None, cx);
                        }
                    }))
                    .on_drag(YearDrag(cx.entity_id()), |_, _, _, cx| {
                        cx.new(|_| gpui::Empty)
                    })
                    .on_drag_move(cx.listener(Self::drag_years))
                    .on_key_down(cx.listener(Self::on_chart_key))
                    .child(bars)
                    .children(ui::focus_ring(focused, tokens::RADIUS, cx)),
            )
            .child(ends)
    }

    fn year_under(&self, x: Pixels, count: usize) -> Option<usize> {
        let chart = self.genre.chart.get();

        bar_at((x - chart.left()).into(), chart.size.width.into(), count)
    }

    fn hover_year(&mut self, at: Option<usize>, cx: &mut Context<Self>) {
        if self.genre.hovered != at {
            self.genre.hovered = at;
            cx.notify();
        }
    }

    fn press_year(&mut self, event: &MouseDownEvent, _: &mut Window, cx: &mut Context<Self>) {
        ui::note_pointer_press(cx);
        let Some(genre) = self.genre() else {
            return;
        };
        let at = self.year_under(event.position.x, genre.years.len());
        let alone = at.and_then(|at| genre.stretch(at, at));

        self.genre.anchor = at;
        self.genre.at = at;
        self.genre.clears = alone.is_some() && alone == self.narrow.years;
        if let Some(at) = at.filter(|_| !self.genre.clears) {
            self.pick_years(at, at, cx);
        }
    }

    fn drag_years(
        &mut self,
        event: &DragMoveEvent<YearDrag>,
        _: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if event.drag(cx).0 != cx.entity_id() {
            return;
        }
        let (Some(anchor), Some(genre)) = (self.genre.anchor, self.genre()) else {
            return;
        };

        // Past either end the range goes up to it.
        let count = genre.years.len();
        let at = match event.event.position.x < event.bounds.left() {
            true => 0,
            false => self
                .year_under(event.event.position.x, count)
                .unwrap_or(count - 1),
        };
        if self.genre.at == Some(at) {
            return;
        }

        self.genre.clears = false;
        self.genre.at = Some(at);
        self.pick_years(anchor, at, cx);
        cx.notify();
    }

    fn on_chart_key(&mut self, event: &KeyDownEvent, _: &mut Window, cx: &mut Context<Self>) {
        let Some(genre) = self.genre() else {
            return;
        };
        let modifiers = event.keystroke.modifiers;
        if modifiers.control || modifiers.alt || modifiers.platform {
            return;
        }

        let last = genre.years.len() - 1;
        let start = self
            .narrow
            .years
            .and_then(|(first, _)| genre.years.iter().position(|&(year, _)| year == first));
        let at = self.genre.at.filter(|&at| at <= last).or(start);
        let to = match event.keystroke.key.as_str() {
            "left" => at.map_or(last, |at| at.saturating_sub(1)),
            "right" => at.map_or(0, |at| (at + 1).min(last)),
            "home" => 0,
            "end" => last,

            "enter" | "space" => {
                cx.stop_propagation();
                let Some(at) = at else {
                    return;
                };

                let alone = genre.stretch(at, at) == self.narrow.years;
                self.genre.anchor = Some(at);
                match alone {
                    true => self.all_years(cx),
                    false => self.pick_years(at, at, cx),
                }
                return;
            }

            _ => return,
        };

        cx.stop_propagation();
        self.genre.at = Some(to);
        if modifiers.shift {
            let anchor = *self.genre.anchor.get_or_insert(at.unwrap_or(to));
            self.pick_years(anchor.min(last), to, cx);
        } else {
            self.genre.anchor = Some(to);
        }
        cx.notify();
    }

    fn artists_section(&mut self, window: &mut Window, cx: &mut Context<Self>) -> Option<Div> {
        let genre = self.genre()?;
        let all = genre.artists.len();
        if all == 0 {
            return None;
        }

        // The picked one stays in sight wherever its place is.
        let picked = self.narrow.artist.clone();
        let count = (ARTISTS + self.genre.more).min(all);
        let shown: Vec<Artist> = genre
            .artists
            .iter()
            .enumerate()
            .filter(|(ix, artist)| *ix < count || Some(&artist.name.text) == picked.as_ref())
            .map(|(_, artist)| artist.clone())
            .collect();

        let mut chips = div().flex().flex_row().flex_wrap().gap(tokens::SPACE_SM);
        for artist in shown {
            chips = chips.child(self.artist_chip(artist, picked.as_deref(), window, cx));
        }

        let head = heading(rox_i18n::t!("order-kind-artists"))
            .when(self.genre.more > 0, |d| {
                d.child(
                    ui::small_button(
                        rox_i18n::t!("genre-page-fewer"),
                        icons::CHEVRON_UP,
                        false,
                        cx.listener(|this, _, _, cx| {
                            this.genre.more = 0;
                            cx.notify();
                        }),
                    )
                    .keyed("genre-page-fewer"),
                )
            })
            .when(count < all, |d| {
                d.child(
                    ui::small_button(
                        rox_i18n::t!("genre-page-more"),
                        icons::CHEVRON_DOWN,
                        false,
                        cx.listener(|this, _, _, cx| {
                            this.genre.more += ARTISTS_MORE;
                            cx.notify();
                        }),
                    )
                    .keyed("genre-page-more"),
                )
            });

        Some(section().child(head).child(chips))
    }

    fn artist_chip(
        &self,
        artist: Artist,
        picked: Option<&str>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> impl IntoElement + use<> {
        let name = artist.name.text.clone();
        let on = picked == Some(name.as_str());
        let id = SharedString::from(format!("genre-page-artist:{name}"));

        let toggled = name.clone();
        let label = div()
            .flex()
            .flex_row()
            .min_w_0()
            .gap(tokens::SPACE_XS)
            .child(div().min_w_0().truncate().child(artist.name.shown()))
            .child(
                div()
                    .flex_none()
                    .text_color(palette::text_muted())
                    .child(format_int(artist.tracks as i64)),
            );
        let chip = chip(id.clone(), label, on, window, cx, move |this, _, cx| {
            this.toggle_artist(&toggled, cx)
        });

        let weak = cx.entity().downgrade();
        div()
            .id((ElementId::from(id), "menu"))
            .max_w_full()
            .child(chip.context_menu(move |menu, window, cx| {
                let Some(this) = weak.upgrade() else {
                    return menu;
                };
                let rows = this.read(cx).artist_rows(&name, cx);
                let ids = {
                    let library = this.read(cx).state.library.read(cx);
                    library
                        .projection()
                        .map(|projection| ids_of(projection, &rows[..rows.len().min(QUEUE_CAP)]))
                        .unwrap_or_default()
                };
                let played = name.clone();

                Self::menu_by(
                    &this,
                    menu,
                    (ids, Some(name.clone())),
                    window,
                    cx,
                    move |this, cx| {
                        let ids = panel::whole_ids(&this.state, &rows, cx);
                        this.play_whole(&ids, played.clone(), cx)
                    },
                )
            }))
    }

    /// An artist's tracks from the picked years, whoever is picked.
    fn artist_rows(&self, name: &str, cx: &gpui::App) -> Vec<u32> {
        let library = self.state.library.read(cx);
        let (Some(projection), Some(genre)) = (library.projection(), self.genre()) else {
            return Vec::new();
        };
        let narrow = Narrow {
            artist: Some(name.to_string()),
            ..self.narrow.clone()
        };

        genre.narrowed(projection, narrow).rows
    }

    fn albums_section(&mut self, window: &mut Window, cx: &mut Context<Self>) -> [Div; 2] {
        let tiles = self.genre().map_or(0, |genre| genre.tiles.len());
        let width = f32::from(self.room(window)) - 2. * WALL_PAD;
        let (lanes, side) = wall(width);
        let line = tile_height(side);
        let count = tiles.div_ceil(lanes);
        self.lanes = lanes;

        let shown = self.genre.lines(count, line);
        let top = line * shown.start as f32;
        let lines = self.tile_lines(shown, lanes, side, cx);

        // What's in view goes by where the wall was last laid out, so a wall that moved is drawn
        // once more.
        let (held, scroll) = (self.genre.wall.clone(), self.genre.scroll.clone());
        let page = cx.entity().downgrade();
        let measure = canvas(
            move |bounds, window, _| {
                let laid = Wall {
                    top: bounds.top() - scroll.bounds().top() - scroll.offset().y,
                    line,
                };
                if held.replace(Some(laid)) == Some(laid) {
                    return;
                }

                window.on_next_frame(move |_, cx| {
                    page.update(cx, |_, cx| cx.notify()).ok();
                });
            },
            |_, _, _, _| {},
        )
        .absolute()
        .size_full();

        let head = heading(rox_i18n::t!("order-kind-albums")).child(
            ui::small_button(
                rox_i18n::t!("power-search-open"),
                icons::EXTERNAL_LINK,
                false,
                cx.listener(|this, _, _, cx| this.open_power_search(cx)),
            )
            .keyed("genre-page-power"),
        );

        let wall = div()
            .relative()
            .w_full()
            .h(line * count as f32)
            .mb(tokens::SPACE_MD)
            .key_context(rox_panel_kit::PANEL_NAV_CONTEXT)
            .track_focus(&self.focus)
            .on_key_down(cx.listener(Self::on_list_key))
            .child(measure)
            .child(div().absolute().top(top).left_0().w_full().children(lines));

        [div().px(px(WALL_PAD)).child(head), wall]
    }

    fn related_section(&mut self, window: &mut Window, cx: &mut Context<Self>) -> Option<Div> {
        let names = self.genre()?.related().to_vec();
        if names.is_empty() {
            return None;
        }

        let mut chips = div().flex().flex_row().flex_wrap().gap(tokens::SPACE_SM);
        for name in names {
            let label = div().min_w_0().truncate().child(name.clone());
            let id = SharedString::from(format!("genre-page-related:{name}"));
            chips = chips.child(chip(
                id,
                label,
                false,
                window,
                cx,
                move |this, window, cx| this.go(Subject::Genre(name.clone()), window, cx),
            ));
        }

        Some(
            section()
                .child(heading(rox_i18n::t!("genre-page-related")))
                .child(chips),
        )
    }
}

/// A name to click, lit while it's picked.
fn chip(
    id: SharedString,
    label: Div,
    on: bool,
    window: &mut Window,
    cx: &mut Context<AlbumPage>,
    act: impl Fn(&mut AlbumPage, &mut Window, &mut Context<AlbumPage>) + 'static,
) -> Stateful<Div> {
    let focus = ui::control_focus(id.clone(), window, cx);
    let focused = focus.is_focused(window);
    let act = Rc::new(act);
    let pressed = act.clone();

    div()
        .id(id)
        .relative()
        .max_w_full()
        .px(tokens::SPACE_SM)
        .py(tokens::SPACE_XS)
        .rounded(tokens::RADIUS)
        .bg(match on {
            true => palette::alpha(palette::accent(), 0x40),
            false => palette::bg_control(),
        })
        .cursor_pointer()
        .when(!on, |d| d.hover(|d| d.bg(palette::bg_control_hover())))
        .key_context(ui::CONTROL_CONTEXT)
        .track_focus(&focus.tab_index(0).tab_stop(true))
        .on_mouse_down(MouseButton::Left, |_, _, cx| ui::note_pointer_press(cx))
        // gpui also sends a click as Enter or Space is let go, and the key has acted by then.
        .on_click(cx.listener(move |this, event: &ClickEvent, window, cx| {
            if !matches!(event, ClickEvent::Keyboard(_)) {
                act(this, window, cx);
            }
        }))
        .on_key_down(cx.listener(move |this, event: &KeyDownEvent, window, cx| {
            let key = event.keystroke.key.as_str();
            if !event.keystroke.modifiers.modified() && matches!(key, "enter" | "space") {
                cx.stop_propagation();
                pressed(this, window, cx);
            }
        }))
        .child(label)
        .children(ui::control_edge(tokens::RADIUS))
        .children(ui::focus_ring(focused, tokens::RADIUS, cx))
}

fn paint_years(
    years: &[(u16, usize)],
    picked: Option<(u16, u16)>,
    lit: Option<usize>,
    bounds: Bounds<Pixels>,
    window: &mut Window,
) {
    let peak = years.iter().map(|&(_, tracks)| tracks).max().unwrap_or(0);
    if peak == 0 {
        return;
    }
    let step = bar_step(bounds.size.width.into(), years.len());
    let gap = if step >= 3. { 1. } else { 0. };

    for (ix, &(year, tracks)) in years.iter().enumerate() {
        let left = bounds.left() + px(step * ix as f32);
        let width = px((step - gap).max(1.));
        let mut bar = |height: Pixels, color| {
            let origin = point(left, bounds.bottom() - height);
            window.paint_quad(fill(Bounds::new(origin, size(width, height)), color));
        };

        let held = picked.is_none_or(|(first, last)| (first..=last).contains(&year));
        if lit == Some(ix) || (picked.is_some() && held) {
            bar(bounds.size.height, palette::alpha(palette::accent(), 0x14));
        }
        if tracks == 0 {
            continue;
        }

        let height = (bounds.size.height * (tracks as f32 / peak as f32)).max(px(2.));
        let color = match (lit == Some(ix), picked.is_some(), held) {
            (true, ..) | (_, true, true) => palette::accent(),
            (_, false, _) => palette::alpha(palette::accent(), 0x99),
            (_, true, false) => palette::alpha(palette::accent(), 0x40),
        };
        bar(height, color);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_point_on_the_chart_is_in_the_bar_drawn_there() {
        assert_eq!(bar_at(0., 100., 10), Some(0));
        assert_eq!(bar_at(99.9, 100., 10), Some(9));
        assert_eq!(bar_at(-1., 100., 10), None);
        assert_eq!(bar_at(100., 100., 10), None);

        // Two bars don't fill a wide chart.
        assert_eq!(bar_at(BAR_MAX + 1., 600., 2), Some(1));
        assert_eq!(bar_at(300., 600., 2), None);
        assert_eq!(bar_at(0., 0., 3), None);
    }

    #[test]
    fn the_first_lines_are_laid_out_before_the_wall_is_measured() {
        let view = GenreView::default();

        assert_eq!(view.lines(100, px(180.)), 0..4);
        assert_eq!(view.lines(2, px(180.)), 0..2);
    }
}
