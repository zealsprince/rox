//! Splits the tiles in two: the wall, which draws again only when the grid changes, and the one
//! tile whose cover moves, drawn over its place in the wall for each frame of its clip.

use super::*;

/// Where the wall last put the tile that's meant to move.
#[derive(Clone, Copy)]
pub(super) struct Spot {
    ix: usize,
    bounds: Bounds<Pixels>,
}

pub(super) struct Wall {
    grid: WeakEntity<GridPanel>,
    _grid_changed: Subscription,
}

impl Wall {
    pub(super) fn new(grid: &Entity<GridPanel>, cx: &mut Context<Self>) -> Self {
        Wall {
            grid: grid.downgrade(),
            _grid_changed: cx.observe(grid, |_, _, cx| cx.notify()),
        }
    }
}

impl Render for Wall {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let list = self
            .grid
            .update(cx, |grid, cx| {
                grid.spot.set(None);
                grid.list(cx)
            })
            .ok();

        div().size_full().children(list)
    }
}

/// Its frames redraw this view and the ones it stands in. The wall beside it replays.
pub(super) struct Stage {
    grid: WeakEntity<GridPanel>,
    _frame: Subscription,
}

impl Stage {
    pub(super) fn new(
        grid: WeakEntity<GridPanel>,
        preview: &Entity<Preview>,
        cx: &mut Context<Self>,
    ) -> Self {
        Stage {
            grid,
            _frame: cx.observe(preview, |_, _, cx| cx.notify()),
        }
    }
}

impl Render for Stage {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        let grid = self.grid.clone();

        // The wall has placed its tiles by the time this is laid out, so the clip follows a
        // scroll in the frame that draws it.
        canvas(
            move |_, window, cx| {
                let (mut tile, bounds) = grid
                    .update(cx, |grid, cx| grid.moving_tile(window, cx))
                    .ok()
                    .flatten()?;
                tile.prepaint_as_root(bounds.origin, bounds.size.into(), window, cx);
                Some(tile)
            },
            |_, tile, window, cx| {
                if let Some(mut tile) = tile {
                    tile.paint(window, cx);
                }
            },
        )
        .size_full()
    }
}

impl GridPanel {
    /// The album whose cover is meant to move: the one under the pointer, or the only one
    /// selected with the pointer on none.
    fn meant(&self) -> Option<usize> {
        if !self.config.animated {
            return None;
        }

        self.core
            .hovered
            .filter(|_| !self.pointer_away)
            .or_else(|| match self.core.selected.len() {
                1 => self.core.selected.iter().next().copied(),
                _ => None,
            })
    }

    pub(super) fn aim(&mut self, cx: &mut Context<Self>) {
        let ix = self.meant();
        let target = ix.and_then(|ix| self.art_id(ix, cx));

        self.aimed = target.and(ix);
        self.preview
            .update(cx, |preview, cx| preview.aim(target, cx));
        self.on_show = self.preview.read(cx).frame().is_some();
    }

    /// Whether the clip stands in for this tile's cover, which leaves its place in the wall bare.
    pub(super) fn moves(&self, ix: usize) -> bool {
        self.on_show && self.aimed == Some(ix)
    }

    /// Reports where the tile landed. Only the tile that's meant to move carries one.
    pub(super) fn spot_probe(&self, ix: usize) -> Option<impl IntoElement + use<>> {
        let spot = (self.aimed == Some(ix)).then(|| self.spot.clone())?;

        Some(
            canvas(
                move |bounds, _, _| spot.set(Some(Spot { ix, bounds })),
                |_, _, _, _| {},
            )
            .absolute()
            .inset_0(),
        )
    }

    fn moving_tile(
        &mut self,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Option<(AnyElement, Bounds<Pixels>)> {
        let Spot { ix, bounds } = self.spot.get().filter(|spot| self.aimed == Some(spot.ix))?;
        let side = bounds.size.width;

        let frame = self.preview.update(cx, |preview, cx| {
            preview.drew(side, window, cx);
            preview.frame()
        })?;
        let dim = self.cells.get(ix)?.dim.unwrap_or(1.);
        let cover = self.cover(ix, side, Some(frame.into()), cx);

        let tile = div()
            .size(side)
            .when(dim < 1., |d| d.opacity(dim))
            .child(cover)
            .into_any_element();
        Some((tile, bounds))
    }
}
