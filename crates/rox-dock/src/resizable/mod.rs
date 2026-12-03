use std::ops::Range;

use gpui::{
    Along, App, Axis, Bounds, Context, ElementId, EventEmitter, IsZero, Pixels, Window, px,
};

use gpui_component::PixelsExt;

mod panel;
mod resize_handle;
pub use panel::*;
pub(crate) use resize_handle::*;

pub use resize_handle::{seams, set_seams};

// Upstream ships 100. This lets a panel shrink to a tab bar plus one line of controls.
pub const PANEL_MIN_SIZE: Pixels = px(40.);

pub fn h_resizable(id: impl Into<ElementId>) -> ResizablePanelGroup {
    ResizablePanelGroup::new(id).axis(Axis::Horizontal)
}

pub fn v_resizable(id: impl Into<ElementId>) -> ResizablePanelGroup {
    ResizablePanelGroup::new(id).axis(Axis::Vertical)
}

pub fn resizable_panel() -> ResizablePanel {
    ResizablePanel::new()
}

#[derive(Debug, Clone)]
pub struct ResizableState {
    axis: Axis,
    panels: Vec<ResizablePanelState>,
    /// Never written by a container fit, so squeezing a layout and restoring it is lossless.
    weights: Vec<Option<Pixels>>,
    sizes: Vec<Pixels>,
    pub(crate) resizing_panel_ix: Option<usize>,
    bounds: Bounds<Pixels>,
}

impl Default for ResizableState {
    fn default() -> Self {
        Self {
            axis: Axis::Horizontal,
            panels: vec![],
            weights: vec![],
            sizes: vec![],
            resizing_panel_ix: None,
            bounds: Bounds::default(),
        }
    }
}

impl ResizableState {
    pub fn sizes(&self) -> &Vec<Pixels> {
        &self.sizes
    }

    /// Dumps read this, not `sizes`, so a layout saved while squeezed keeps its real proportions.
    pub fn weights(&self) -> Vec<Pixels> {
        self.weights
            .iter()
            .zip(&self.sizes)
            .map(|(w, s)| w.unwrap_or(*s))
            .collect()
    }

    pub(crate) fn shares(&self) -> Shares {
        Shares {
            weights: self.weights.clone(),
            sizes: self.sizes.clone(),
        }
    }

    /// False when the split no longer has as many panels as when the shares were taken.
    pub(crate) fn restore(&mut self, shares: &Shares, cx: &mut Context<Self>) -> bool {
        if shares.sizes.len() != self.panels.len() || shares.weights.len() != self.panels.len() {
            return false;
        }

        self.weights = shares.weights.clone();
        self.sizes = shares.sizes.clone();
        for (panel, size) in self.panels.iter_mut().zip(&self.sizes) {
            panel.size = Some(*size);
        }
        self.adjust_to_container_size(cx);
        cx.notify();
        true
    }

    pub(crate) fn insert_panel(
        &mut self,
        size: Option<Pixels>,
        ix: Option<usize>,
        cx: &mut Context<Self>,
    ) {
        let panel_state = ResizablePanelState {
            size,
            ..Default::default()
        };

        let weight = size;
        let size = size.unwrap_or(PANEL_MIN_SIZE);

        let container_size = self.container_size().max(px(1.));
        let total_leftover_size = (container_size - size).max(px(1.));

        for (i, panel) in self.panels.iter_mut().enumerate() {
            let ratio = self.sizes[i] / container_size;
            self.sizes[i] = total_leftover_size * ratio;
            panel.size = Some(self.sizes[i]);
        }

        for (w, s) in self.weights.iter_mut().zip(&self.sizes) {
            if w.is_some() {
                *w = Some(*s);
            }
        }

        if let Some(ix) = ix {
            self.panels.insert(ix, panel_state);
            self.weights.insert(ix, weight);
            self.sizes.insert(ix, size);
        } else {
            self.panels.push(panel_state);
            self.weights.push(weight);
            self.sizes.push(size);
        };

        cx.notify();
    }

    pub(crate) fn sync_panels_count(
        &mut self,
        axis: Axis,
        panels_count: usize,
        cx: &mut Context<Self>,
    ) {
        let mut changed = self.axis != axis;
        self.axis = axis;

        if panels_count > self.panels.len() {
            let diff = panels_count - self.panels.len();
            self.panels
                .extend(vec![ResizablePanelState::default(); diff]);

            self.weights.extend(vec![None; diff]);
            self.sizes.extend(vec![PANEL_MIN_SIZE; diff]);
            changed = true;
        }

        if panels_count < self.panels.len() {
            self.panels.truncate(panels_count);
            self.weights.truncate(panels_count);
            self.sizes.truncate(panels_count);
            changed = true;
        }

        if changed {
            self.adjust_to_container_size(cx);
        }
    }

    pub(crate) fn update_panel_size(
        &mut self,
        panel_ix: usize,
        bounds: Bounds<Pixels>,
        size_range: Range<Pixels>,
        cx: &mut Context<Self>,
    ) {
        let size = bounds.size.along(self.axis);
        // Upstream keyed this off size == PANEL_MIN_SIZE, which misfires when a real share equals
        // it.
        let mut changed = false;
        if self.weights[panel_ix].is_none() {
            self.weights[panel_ix] = Some(size);
            self.sizes[panel_ix] = size;
            self.panels[panel_ix].size = Some(size);
            changed = true;
        }

        let panel = &mut self.panels[panel_ix];
        if panel.bounds != bounds || panel.size_range != size_range {
            panel.bounds = bounds;
            panel.size_range = size_range;
            changed = true;
        }
        if changed {
            cx.notify();
        }
    }

    pub(crate) fn move_panel(&mut self, from_ix: usize, to_ix: usize, cx: &mut Context<Self>) {
        if from_ix == to_ix || from_ix >= self.panels.len() || to_ix >= self.panels.len() {
            return;
        }
        let panel = self.panels.remove(from_ix);
        self.panels.insert(to_ix, panel);
        let weight = self.weights.remove(from_ix);
        self.weights.insert(to_ix, weight);
        let size = self.sizes.remove(from_ix);
        self.sizes.insert(to_ix, size);
        cx.notify();
    }

    pub(crate) fn remove_panel(&mut self, panel_ix: usize, cx: &mut Context<Self>) {
        self.panels.remove(panel_ix);
        self.weights.remove(panel_ix);
        self.sizes.remove(panel_ix);
        if let Some(resizing_panel_ix) = self.resizing_panel_ix {
            if resizing_panel_ix > panel_ix {
                self.resizing_panel_ix = Some(resizing_panel_ix - 1);
            }
        }
        self.adjust_to_container_size(cx);
    }

    pub(crate) fn replace_panel(
        &mut self,
        panel_ix: usize,
        panel: ResizablePanelState,
        cx: &mut Context<Self>,
    ) {
        let old_size = self.sizes[panel_ix];

        self.panels[panel_ix] = panel;
        self.sizes[panel_ix] = old_size;
        self.adjust_to_container_size(cx);
    }

    pub(crate) fn clear(&mut self) {
        self.panels.clear();
        self.weights.clear();
        self.sizes.clear();
    }

    #[inline]
    pub(crate) fn container_size(&self) -> Pixels {
        self.bounds.size.along(self.axis)
    }

    pub(crate) fn bounds(&self) -> Bounds<Pixels> {
        self.bounds
    }

    pub(crate) fn panel_bounds(&self, ix: usize) -> Option<Bounds<Pixels>> {
        self.panels.get(ix).map(|panel| panel.bounds)
    }

    pub(crate) fn done_resizing(&mut self, cx: &mut Context<Self>) {
        self.resizing_panel_ix = None;
        cx.emit(ResizablePanelEvent::Resized);
    }

    fn panel_size_range(&self, ix: usize) -> Range<Pixels> {
        let Some(panel) = self.panels.get(ix) else {
            return PANEL_MIN_SIZE..Pixels::MAX;
        };

        panel.size_range.clone()
    }

    fn sync_real_panel_sizes(&mut self, _: &App) {
        for (i, panel) in self.panels.iter().enumerate() {
            self.sizes[i] = panel.bounds.size.along(self.axis);
        }
    }

    fn resize_panel(&mut self, ix: usize, size: Pixels, _: &mut Window, cx: &mut Context<Self>) {
        if ix >= self.sizes.len().saturating_sub(1) {
            return;
        }
        self.sync_real_panel_sizes(cx);
        let old = self.sizes.clone();
        let n = old.len();

        let delta = size - old[ix];
        if delta == px(0.) {
            return;
        }

        let min_of = |i: usize| self.panel_size_range(i).start;
        let max_of = |i: usize| self.panel_size_range(i).end;
        let grow_room = |i: usize| (max_of(i) - old[i]).max(px(0.));
        let shrink_room = |i: usize| (old[i] - min_of(i)).max(px(0.));

        let (grow, shrink, want) = if delta > px(0.) {
            let grow: Vec<usize> = (0..=ix).rev().collect();
            let shrink: Vec<usize> = (ix + 1..n).collect();
            (grow, shrink, delta)
        } else {
            let grow: Vec<usize> = (ix + 1..n).collect();
            let shrink: Vec<usize> = (0..=ix).rev().collect();
            (grow, shrink, -delta)
        };

        let growable = grow.iter().fold(px(0.), |acc, &i| acc + grow_room(i));
        let shrinkable = shrink.iter().fold(px(0.), |acc, &i| acc + shrink_room(i));
        let applied = want.min(growable).min(shrinkable);
        if applied <= px(0.) {
            return;
        }

        let mut new = old.clone();
        let mut remaining = applied;
        for &i in &grow {
            if remaining <= px(0.) {
                break;
            }
            let take = remaining.min(grow_room(i));
            new[i] += take;
            remaining -= take;
        }
        let mut remaining = applied;
        for &i in &shrink {
            if remaining <= px(0.) {
                break;
            }
            let take = remaining.min(shrink_room(i));
            new[i] -= take;
            remaining -= take;
        }

        for (i, s) in new.iter().enumerate() {
            self.panels[i].size = Some(*s);
        }

        self.weights = new.iter().map(|s| Some(*s)).collect();
        self.sizes = new;
        cx.notify();
    }

    /// Writes only the display sizes. Clamping is lossy, and feeding it back into the weights (as
    /// upstream does) rewrites the split for good after any pass through a small window.
    fn adjust_to_container_size(&mut self, cx: &mut Context<Self>) {
        if self.container_size().is_zero() {
            return;
        }

        let container = self.container_size().as_f32();
        let n = self.panels.len();
        if n == 0 {
            return;
        }

        let weights: Vec<f32> = self
            .weights
            .iter()
            .zip(&self.sizes)
            .map(|(w, s)| w.unwrap_or(*s).as_f32())
            .collect();
        let ranges: Vec<Range<Pixels>> = (0..n).map(|i| self.panel_size_range(i)).collect();

        let mut fixed: Vec<Option<f32>> = vec![None; n];
        loop {
            let fixed_total: f32 = fixed.iter().flatten().sum();
            let flex: Vec<usize> = (0..n).filter(|i| fixed[*i].is_none()).collect();
            if flex.is_empty() {
                break;
            }
            let remaining = (container - fixed_total).max(0.);
            let flex_weight: f32 = flex.iter().map(|i| weights[*i]).sum();

            let mut clamped_any = false;
            for &i in &flex {
                let ratio = if flex_weight > 0. {
                    weights[i] / flex_weight
                } else {
                    1. / flex.len() as f32
                };
                let target = remaining * ratio;
                let min = ranges[i].start.as_f32();
                let max = ranges[i].end.as_f32();
                if target < min {
                    fixed[i] = Some(min);
                    clamped_any = true;
                } else if target > max {
                    fixed[i] = Some(max);
                    clamped_any = true;
                }
            }

            if !clamped_any {
                for &i in &flex {
                    let ratio = if flex_weight > 0. {
                        weights[i] / flex_weight
                    } else {
                        1. / flex.len() as f32
                    };
                    fixed[i] = Some(remaining * ratio);
                }
                break;
            }
        }

        for i in 0..n {
            let size = px(fixed[i].unwrap_or(weights[i]));
            self.sizes[i] = size;
            self.panels[i].size = Some(size);
        }
        cx.notify();
    }
}

impl EventEmitter<ResizablePanelEvent> for ResizableState {}

#[derive(Debug, Clone, Default, PartialEq)]
pub struct Shares {
    weights: Vec<Option<Pixels>>,
    sizes: Vec<Pixels>,
}

impl Shares {
    #[cfg(test)]
    pub(crate) fn of(sizes: &[Pixels]) -> Self {
        Self {
            weights: sizes.iter().copied().map(Some).collect(),
            sizes: sizes.to_vec(),
        }
    }

    pub(crate) fn size(&self, ix: usize) -> Option<Pixels> {
        let weight = self.weights.get(ix).copied().flatten();
        weight.or_else(|| self.sizes.get(ix).copied())
    }
}

#[derive(Debug, Clone)]
pub(crate) struct ResizablePanelState {
    pub size: Option<Pixels>,
    pub size_range: Range<Pixels>,
    bounds: Bounds<Pixels>,
}

impl Default for ResizablePanelState {
    fn default() -> Self {
        Self {
            size: None,
            // Unbounded, not the derived Default's 0..0, which clamps a fresh entry to 0 before its
            // paint.
            size_range: PANEL_MIN_SIZE..Pixels::MAX,
            bounds: Bounds::default(),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use gpui::{AppContext as _, TestAppContext, point, size};

    fn total(state: &ResizableState) -> f32 {
        state.sizes.iter().map(|s| s.as_f32()).sum()
    }

    fn make_state(sizes: &[f32], ranges: &[Range<Pixels>], container: f32) -> ResizableState {
        let panels = sizes
            .iter()
            .zip(ranges)
            .map(|(&s, r)| ResizablePanelState {
                size: Some(px(s)),
                size_range: r.clone(),
                bounds: Bounds::default(),
            })
            .collect();
        ResizableState {
            axis: Axis::Horizontal,
            panels,
            weights: sizes.iter().map(|&s| Some(px(s))).collect(),
            sizes: sizes.iter().map(|&s| px(s)).collect(),
            resizing_panel_ix: None,
            bounds: Bounds {
                origin: point(px(0.), px(0.)),
                size: size(px(container), px(100.)),
            },
        }
    }

    fn set_container(state: &mut ResizableState, container: f32) {
        state.bounds.size.width = px(container);
    }

    fn open() -> Range<Pixels> {
        PANEL_MIN_SIZE..Pixels::MAX
    }

    #[gpui::test]
    fn adjust_keeps_total_at_container_size(cx: &mut TestAppContext) {
        let entity = cx.new(|_| make_state(&[100., 300.], &[open(), open()], 1000.));
        entity.update(cx, |state, cx| {
            state.adjust_to_container_size(cx);

            assert!((total(state) - 1000.).abs() < 0.5);
            assert!((state.sizes[0].as_f32() - 250.).abs() < 0.5);
            assert!((state.sizes[1].as_f32() - 750.).abs() < 0.5);
        });
    }

    #[gpui::test]
    fn adjust_pins_a_fixed_range_panel(cx: &mut TestAppContext) {
        let entity = cx.new(|_| make_state(&[80., 200.], &[px(80.)..px(80.), open()], 1000.));
        entity.update(cx, |state, cx| {
            state.adjust_to_container_size(cx);
            assert!((state.sizes[0].as_f32() - 80.).abs() < 0.5);
            assert!((state.sizes[1].as_f32() - 920.).abs() < 0.5);
            assert!((total(state) - 1000.).abs() < 0.5);
        });
    }

    #[gpui::test]
    fn adjust_respects_max_and_hands_slack_to_others(cx: &mut TestAppContext) {
        let entity = cx.new(|_| make_state(&[100., 100.], &[px(40.)..px(150.), open()], 1000.));
        entity.update(cx, |state, cx| {
            state.adjust_to_container_size(cx);
            assert!(state.sizes[0].as_f32() <= 150.5);
            assert!((total(state) - 1000.).abs() < 0.5);
        });
    }

    #[gpui::test]
    fn adjust_round_trip_restores_shares(cx: &mut TestAppContext) {
        let entity = cx.new(|_| {
            make_state(
                &[934., 320.],
                &[px(40.)..Pixels::MAX, px(120.)..Pixels::MAX],
                1254.,
            )
        });
        entity.update(cx, |state, cx| {
            set_container(state, 320.);
            state.adjust_to_container_size(cx);

            assert!((state.sizes[1].as_f32() - 120.).abs() < 0.5);
            assert!((state.sizes[0].as_f32() - 200.).abs() < 0.5);

            set_container(state, 1254.);
            state.adjust_to_container_size(cx);
            assert!((state.sizes[0].as_f32() - 934.).abs() < 0.5);
            assert!((state.sizes[1].as_f32() - 320.).abs() < 0.5);
        });
    }

    #[gpui::test]
    fn drag_reanchors_weights(cx: &mut TestAppContext) {
        let entity = cx.new(|_| {
            let mut s = make_state(&[300., 700.], &[open(), open()], 1000.);
            for (i, p) in s.panels.iter_mut().enumerate() {
                let x = [0., 300.][i];
                let w = [300., 700.][i];
                p.bounds = Bounds {
                    origin: point(px(x), px(0.)),
                    size: size(px(w), px(100.)),
                };
            }
            s
        });
        let window = cx.add_window(|_, _| DragPanel);
        window
            .update(cx, |_, window, cx| {
                entity.update(cx, |state, cx| {
                    state.resize_panel(0, px(400.), window, cx);
                    let weights = state.weights();
                    assert_eq!(weights.len(), 2);
                    assert!((weights[0].as_f32() - 400.).abs() < 0.5);
                    assert!((weights[1].as_f32() - 600.).abs() < 0.5);
                });
            })
            .unwrap();
    }

    #[gpui::test]
    fn adjust_on_zero_container_is_a_noop(cx: &mut TestAppContext) {
        let entity = cx.new(|_| {
            let mut s = make_state(&[100., 200.], &[open(), open()], 0.);
            s.bounds = Bounds::default();
            s
        });
        entity.update(cx, |state, cx| {
            let before = state.sizes.clone();
            state.adjust_to_container_size(cx);
            assert_eq!(state.sizes, before);
        });
    }

    #[gpui::test]
    fn adjust_with_all_pinned_does_not_divide_by_zero(cx: &mut TestAppContext) {
        let entity =
            cx.new(|_| make_state(&[80., 120.], &[px(80.)..px(80.), px(120.)..px(120.)], 1000.));
        entity.update(cx, |state, cx| {
            state.adjust_to_container_size(cx);
            assert!((state.sizes[0].as_f32() - 80.).abs() < 0.5);
            assert!((state.sizes[1].as_f32() - 120.).abs() < 0.5);
        });
    }

    #[gpui::test]
    fn insert_panel_keeps_total_at_container(cx: &mut TestAppContext) {
        let entity = cx.new(|_| make_state(&[400., 600.], &[open(), open()], 1000.));
        entity.update(cx, |state, cx| {
            state.insert_panel(Some(px(200.)), Some(1), cx);
            assert_eq!(state.panels.len(), 3);
            assert_eq!(state.sizes.len(), 3);

            assert!((state.sizes[1].as_f32() - 200.).abs() < 1.0);
            assert!((total(state) - 1000.).abs() < 1.0);
        });
    }

    #[gpui::test]
    fn sync_panels_count_grows_and_shrinks(cx: &mut TestAppContext) {
        let entity = cx.new(|_| make_state(&[500., 500.], &[open(), open()], 1000.));
        entity.update(cx, |state, cx| {
            state.sync_panels_count(Axis::Horizontal, 4, cx);
            assert_eq!(state.panels.len(), 4);
            assert_eq!(state.sizes.len(), 4);

            assert!((total(state) - 1000.).abs() < 1.0);

            state.sync_panels_count(Axis::Horizontal, 1, cx);
            assert_eq!(state.panels.len(), 1);
            assert_eq!(state.sizes.len(), 1);
        });
    }

    #[gpui::test]
    fn remove_panel_reindexes_resizing_ix(cx: &mut TestAppContext) {
        let entity = cx.new(|_| {
            let mut s = make_state(&[300., 300., 400.], &[open(), open(), open()], 1000.);

            s.resizing_panel_ix = Some(2);
            s
        });
        entity.update(cx, |state, cx| {
            state.remove_panel(0, cx);
            assert_eq!(state.panels.len(), 2);
            assert_eq!(state.resizing_panel_ix, Some(1));
        });
    }

    #[gpui::test]
    fn move_panel_carries_size_along(cx: &mut TestAppContext) {
        let entity = cx.new(|_| make_state(&[100., 200., 300.], &[open(), open(), open()], 600.));
        entity.update(cx, |state, cx| {
            state.move_panel(0, 2, cx);

            assert_eq!(state.sizes[2].as_f32(), 100.);
            assert_eq!(state.sizes[0].as_f32(), 200.);
            assert_eq!(state.sizes[1].as_f32(), 300.);
        });
    }

    #[gpui::test]
    fn move_panel_out_of_range_is_a_noop(cx: &mut TestAppContext) {
        let entity = cx.new(|_| make_state(&[100., 200.], &[open(), open()], 300.));
        entity.update(cx, |state, cx| {
            let before = state.sizes.clone();
            state.move_panel(0, 5, cx);
            state.move_panel(0, 0, cx);
            assert_eq!(state.sizes, before);
        });
    }

    #[gpui::test]
    fn resize_moves_the_boundary_and_conserves_total(cx: &mut TestAppContext) {
        let entity = cx.new(|_| {
            let mut s = make_state(&[300., 300., 400.], &[open(), open(), open()], 1000.);
            for (i, p) in s.panels.iter_mut().enumerate() {
                let x = [0., 300., 600.][i];
                let w = [300., 300., 400.][i];
                p.bounds = Bounds {
                    origin: point(px(x), px(0.)),
                    size: size(px(w), px(100.)),
                };
            }
            s
        });
        let window = cx.add_window(|_, _| DragPanel);
        let before = 1000.;
        window
            .update(cx, |_, window, cx| {
                entity.update(cx, |state, cx| {
                    state.resize_panel(0, px(400.), window, cx);
                    assert!(
                        (total(state) - before).abs() < 1.0,
                        "resize changed the total"
                    );

                    assert!(state.sizes[0].as_f32() > 300.);
                });
            })
            .unwrap();
    }

    #[gpui::test]
    fn resize_cannot_shrink_a_pinned_neighbor(cx: &mut TestAppContext) {
        let entity = cx.new(|_| {
            let mut s = make_state(
                &[300., 200., 500.],
                &[open(), px(200.)..px(200.), open()],
                1000.,
            );
            for (i, p) in s.panels.iter_mut().enumerate() {
                let x = [0., 300., 500.][i];
                let w = [300., 200., 500.][i];
                p.bounds = Bounds {
                    origin: point(px(x), px(0.)),
                    size: size(px(w), px(100.)),
                };
            }
            s
        });
        let window = cx.add_window(|_, _| DragPanel);
        window
            .update(cx, |_, window, cx| {
                entity.update(cx, |state, cx| {
                    state.resize_panel(0, px(400.), window, cx);

                    assert_eq!(state.sizes[1].as_f32(), 200.);
                    assert!((total(state) - 1000.).abs() < 1.0);
                });
            })
            .unwrap();
    }
}
