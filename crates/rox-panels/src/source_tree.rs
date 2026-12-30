//! The Source Tree panel: a plugin source's nodes as a tree, each node's children read when
//! it's first opened. Picking a node shows its page in an External Sources panel on the same
//! source, the way the Folder Tree drives a Library panel. The tree lists nodes only: the
//! tracks, sections and notices on a page stay in that panel.

use std::sync::Arc;
use std::time::Duration;

use gpui::{
    App, AsyncApp, Context, Div, EventEmitter, FocusHandle, Focusable, KeyDownEvent, MouseButton,
    MouseDownEvent, ScrollStrategy, SharedString, Stateful, Subscription, Task,
    UniformListScrollHandle, WeakEntity, Window, div, prelude::*, px, svg, uniform_list,
};
use gpui_component::menu::{ContextMenuExt, PopupMenu, PopupMenuItem};
use gpui_component::scroll::Scrollbar;
use gpui_component::{Icon, Placement, Sizable};
use rox_dock::{Panel, PanelEvent, PanelView, TabPanel};
use rox_panel_api::spin::Spinner;
use rox_services::plugins::{self, Entry, NodeKind, Target, Unavailable};
use serde::{Deserialize, Serialize};

use crate::assets::icons;
use crate::catalog::LibraryEvent;
use crate::design::{palette, tokens};
use crate::panel::{self, AppState, PageBody, PanelChrome, PanelSettings, Query, Section, Tone};
use crate::panel_settings;
use crate::source_browser;

const ROW_H: f32 = 26.;

const INDENT: f32 = 14.;

/// The most pages read for one node's children. A node's page holds its tracks too, so a node
/// with thousands of tracks and a few children would otherwise page on for all of them.
const PAGE_CAP: usize = 50;

const NODE_CAP: usize = 2000;

/// The most nodes the whole tree holds. A plugin that lists a node under itself would let the
/// tree grow by `NODE_CAP` on every open. Ten full reads leaves room for any real catalogue,
/// and walking that many rows on each relist stays cheap.
const TREE_CAP: usize = 20_000;

/// How long the cursor rests before the linked panel follows it, so arrowing past a run of
/// nodes asks the plugin only for the one it stops on.
const SETTLE: Duration = Duration::from_millis(200);

#[derive(Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct SourceTreeConfig {
    #[serde(flatten)]
    pub chrome: PanelChrome,
    /// The plugin source the tree lists, as `plugin:<id>`.
    pub source: String,
    /// The node whose children are the top of the tree. Without one, the source's roots are.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub root: Option<String>,
}

/// An album or a playlist holds tracks, so it never opens in the tree.
fn is_leaf(kind: Option<NodeKind>) -> bool {
    matches!(kind, Some(NodeKind::Album | NodeKind::Playlist))
}

fn nodes_of(entries: Vec<Entry>) -> impl Iterator<Item = Target> {
    entries.into_iter().filter_map(|entry| match entry {
        Entry::Node {
            id,
            title,
            collection,
            kind,
            ..
        } => Some(Target {
            id,
            title,
            collection,
            kind,
        }),

        Entry::Track(_) | Entry::Section { .. } => None,
    })
}

#[derive(Clone, Debug, Default, PartialEq)]
enum Kids {
    #[default]
    Unread,
    Reading,
    Read(Vec<usize>),
    Failed(String),
}

#[derive(Debug)]
struct Node {
    target: Target,
    parent: Option<usize>,
    depth: usize,
    open: bool,
    kids: Kids,
    /// Its children were cut short by `TREE_CAP`.
    cut: bool,
}

impl Node {
    /// Whether the node shows a chevron: not a leaf, and not read to have no children.
    fn opens(&self) -> bool {
        !is_leaf(self.target.kind)
            && !matches!(&self.kids, Kids::Read(kids) if kids.is_empty() && !self.cut)
    }
}

/// What a read lists the children of.
#[derive(Clone, Copy, Debug, PartialEq)]
enum Under {
    Top,
    Node(usize),
}

#[derive(Clone, Copy, Debug, PartialEq)]
enum Line {
    Node(usize),
    /// The note under an open node whose children couldn't be read.
    Failed(usize),
    /// The note under an open node whose children ran past `TREE_CAP`.
    Cut(usize),
}

#[derive(Default)]
struct Tree {
    nodes: Vec<Node>,
    top: Kids,
    generation: u64,
    /// A rooted tree's root node, which heads every path so the trail matches a walk there.
    above: Vec<Target>,
}

impl Tree {
    fn reset(&mut self) {
        self.nodes.clear();
        self.top = Kids::Unread;
        self.above.clear();
        self.generation += 1;
    }

    /// Finds the root `root` among the source's `roots`, read at `generation`. A root nested
    /// deeper isn't found, and its paths start under it.
    fn lift(&mut self, generation: u64, roots: Vec<Target>, root: &str) {
        if generation != self.generation {
            return;
        }

        self.above = roots
            .into_iter()
            .filter(|node| node.id == root)
            .take(1)
            .collect();
    }

    fn kids_mut(&mut self, under: Under) -> Option<&mut Kids> {
        match under {
            Under::Top => Some(&mut self.top),
            Under::Node(ix) => self.nodes.get_mut(ix).map(|node| &mut node.kids),
        }
    }

    fn begin(&mut self, under: Under) -> u64 {
        if let Some(kids) = self.kids_mut(under) {
            *kids = Kids::Reading;
        }

        self.generation
    }

    /// Lands a read begun at `generation`, saying whether it still belonged to this tree.
    fn land(&mut self, generation: u64, under: Under, read: Result<Vec<Target>, String>) -> bool {
        if generation != self.generation || !matches!(self.kids_mut(under), Some(Kids::Reading)) {
            return false;
        }

        let mut cut = false;
        let kids = match read {
            Ok(mut targets) => {
                let room = TREE_CAP.saturating_sub(self.nodes.len());
                if targets.len() > room {
                    targets.truncate(room);
                    cut = true;
                }

                let (parent, depth) = match under {
                    Under::Top => (None, 0),
                    Under::Node(ix) => (Some(ix), self.nodes[ix].depth + 1),
                };

                let start = self.nodes.len();
                self.nodes.extend(targets.into_iter().map(|target| Node {
                    target,
                    parent,
                    depth,
                    open: false,
                    kids: Kids::Unread,
                    cut: false,
                }));
                Kids::Read((start..self.nodes.len()).collect())
            }

            Err(e) => Kids::Failed(e),
        };

        if let Some(slot) = self.kids_mut(under) {
            *slot = kids;
        }
        if let Under::Node(ix) = under {
            self.nodes[ix].cut = cut;
        }
        true
    }

    /// Opens or closes the node at `ix`, saying whether its children need reading.
    fn toggle(&mut self, ix: usize) -> bool {
        let Some(node) = self.nodes.get_mut(ix) else {
            return false;
        };
        if !node.opens() {
            return false;
        }

        node.open = !node.open;
        node.open && matches!(node.kids, Kids::Unread | Kids::Failed(_))
    }

    fn collapse_all(&mut self) {
        for node in &mut self.nodes {
            node.open = false;
        }
    }

    fn lines(&self) -> Vec<Line> {
        let mut out = Vec::new();
        if let Kids::Read(top) = &self.top {
            for &ix in top {
                self.walk(ix, &mut out);
            }
        }

        out
    }

    fn walk(&self, ix: usize, out: &mut Vec<Line>) {
        out.push(Line::Node(ix));

        let node = &self.nodes[ix];
        if !node.open {
            return;
        }

        match &node.kids {
            Kids::Read(kids) => {
                for &kid in kids {
                    self.walk(kid, out);
                }
                if node.cut {
                    out.push(Line::Cut(ix));
                }
            }

            Kids::Failed(_) => out.push(Line::Failed(ix)),

            Kids::Unread | Kids::Reading => {}
        }
    }

    /// The nodes from the top of the source down to `ix`, the root's own first.
    fn path(&self, ix: usize) -> Vec<Target> {
        let mut path = Vec::new();
        let mut at = Some(ix);
        while let Some(ix) = at {
            let node = &self.nodes[ix];
            path.push(node.target.clone());
            at = node.parent;
        }

        path.extend(self.above.iter().cloned());
        path.reverse();
        path
    }

    fn descends(&self, ix: usize, from: usize) -> bool {
        let mut at = self.nodes.get(ix).and_then(|node| node.parent);
        while let Some(parent) = at {
            if parent == from {
                return true;
            }
            at = self.nodes[parent].parent;
        }

        false
    }
}

/// Reads the nodes listed under `node`, or under the roots without one, following the page
/// cursor up to the caps.
async fn read_nodes(
    this: &WeakEntity<SourceTreePanel>,
    source: &str,
    node: Option<String>,
    cx: &mut AsyncApp,
) -> Result<Vec<Target>, String> {
    let mut nodes = Vec::new();
    let mut cursor = None;

    for _ in 0..PAGE_CAP {
        let task = this
            .update(cx, |_, cx| {
                plugins::browse(source, node.clone(), None, cursor.take(), Vec::new(), cx)
            })
            .map_err(|e| e.to_string())?;
        let page = task.await?;
        nodes.extend(nodes_of(page.entries));

        cursor = page.cursor;
        if cursor.is_none() || nodes.len() >= NODE_CAP {
            break;
        }
    }

    if cursor.is_some() {
        log::debug!("source tree: {source} lists more under {node:?} than the tree reads");
    }

    nodes.truncate(NODE_CAP);
    Ok(nodes)
}

/// Opens an External Sources panel at `path` in the tree's window, to the right of the tree's
/// tab group. A group that can't split, like a composite's slot, takes it as a tab in the
/// window's largest other group, or as a tab beside the tree when there's none. A window with
/// no tab group, like a popped-out tree, falls back to the Go to path, which opens one in the
/// front window.
fn open_beside(
    group: Option<WeakEntity<TabPanel>>,
    state: AppState,
    source: String,
    path: Vec<Target>,
    window: &mut Window,
    cx: &mut App,
) {
    // A popped-out tree keeps the group it left, so the window has to match too.
    let group = group
        .and_then(|group| group.upgrade())
        .filter(|group| source_browser::in_window(group, window, cx));

    if let Some(group) = group.clone().filter(|group| group.read(cx).splits()) {
        let browser: Arc<dyn PanelView> = Arc::new(source_browser::opened_along(
            state, source, &path, window, cx,
        ));
        group.update(cx, |group, cx| {
            group.add_panel_at(browser, Placement::Right, None, window, cx)
        });
        return;
    }

    let others = state
        .tab_hosts
        .read(cx)
        .groups()
        .into_iter()
        .filter(|other| source_browser::in_window(other, window, cx))
        .filter(|other| Some(other.entity_id()) != group.as_ref().map(|own| own.entity_id()));
    let host = TabPanel::largest(others, cx).or(group);

    if let Some(host) = host {
        let browser: Arc<dyn PanelView> = Arc::new(source_browser::opened_along(
            state, source, &path, window, cx,
        ));
        host.update(cx, |host, cx| host.add_panel(browser, window, cx));
        return;
    }

    let Some(node) = path.last().cloned() else {
        return;
    };
    rox_panel_api::openers::go_to_source(state, source, node, window, cx);
}

pub struct SourceTreePanel {
    state: AppState,
    config: SourceTreeConfig,
    label: SharedString,
    tree: Tree,
    lines: Vec<Line>,
    unavailable: Option<Unavailable>,
    picked: Option<usize>,
    /// The cursor's wait to settle before the linked panel follows it.
    settle: Option<Task<()>>,
    /// An External Sources panel asked for and not yet in the window.
    opening: bool,
    scroll: UniformListScrollHandle,
    focus: FocusHandle,
    tab_panel: Option<WeakEntity<TabPanel>>,
    _library_changed: Subscription,
}

impl SourceTreePanel {
    pub fn new(
        state: AppState,
        config: SourceTreeConfig,
        _window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        // The same signal the External Sources panel retries on.
        let _library_changed = cx.subscribe(
            &state.library,
            |this: &mut Self, _, event: &LibraryEvent, cx| {
                if matches!(event, LibraryEvent::Updated) && this.retry_if_back(cx) {
                    cx.notify();
                }
            },
        );

        let mut panel = SourceTreePanel {
            state,
            config,
            label: SharedString::default(),
            tree: Tree::default(),
            lines: Vec::new(),
            unavailable: None,
            picked: None,
            settle: None,
            opening: false,
            scroll: UniformListScrollHandle::new(),
            focus: cx.focus_handle().tab_stop(true),
            tab_panel: None,
            _library_changed,
        };

        if !panel.config.source.is_empty() {
            panel.label = source_browser::source_label(&panel.config.source).into();
            panel.load(cx);
        }

        panel
    }

    pub fn source(&self) -> &str {
        &self.config.source
    }

    fn choose(&mut self, source: String, cx: &mut Context<Self>) {
        if source == self.config.source {
            return;
        }

        // A root is a node of the source it came with.
        self.config.source = source;
        self.config.root = None;
        self.label = source_browser::source_label(&self.config.source).into();

        self.load(cx);
        panel::refresh_tab_panel(&self.tab_panel, cx);
    }

    fn load(&mut self, cx: &mut Context<Self>) {
        self.tree.reset();
        self.lines.clear();
        self.picked = None;
        self.settle = None;
        self.unavailable = None;

        self.read(Under::Top, cx);
        if let Some(root) = self.config.root.clone() {
            self.read_above(root, cx);
        }
    }

    fn read_above(&mut self, root: String, cx: &mut Context<Self>) {
        let generation = self.tree.generation;
        let source = self.config.source.clone();

        cx.spawn(async move |this, cx| {
            let Ok(roots) = read_nodes(&this, &source, None, cx).await else {
                return;
            };
            this.update(cx, |this, _| this.tree.lift(generation, roots, &root))
                .ok();
        })
        .detach();
    }

    fn read(&mut self, under: Under, cx: &mut Context<Self>) {
        let generation = self.tree.begin(under);
        let source = self.config.source.clone();
        let node = match under {
            Under::Top => self.config.root.clone(),
            Under::Node(ix) => self.tree.nodes.get(ix).map(|node| node.target.id.clone()),
        };

        cx.spawn(async move |this, cx| {
            let read = read_nodes(&this, &source, node, cx).await;
            this.update(cx, |this, cx| this.landed(generation, under, read, cx))
                .ok();
        })
        .detach();
        cx.notify();
    }

    fn landed(
        &mut self,
        generation: u64,
        under: Under,
        read: Result<Vec<Target>, String>,
        cx: &mut Context<Self>,
    ) {
        let failed = read.is_err();
        if !self.tree.land(generation, under, read) {
            return;
        }

        self.unavailable = match failed {
            true => plugins::unavailable(self.source()),
            false => None,
        };

        self.relist();
        cx.notify();
    }

    fn retry_if_back(&mut self, cx: &mut Context<Self>) -> bool {
        let back = self.unavailable.is_some()
            && self.tree.top != Kids::Reading
            && plugins::answers(self.source());
        if !back {
            return false;
        }

        self.load(cx);
        true
    }

    fn relist(&mut self) {
        self.lines = self.tree.lines();
    }

    fn picked_line(&self) -> Option<usize> {
        let picked = self.picked?;
        self.lines
            .iter()
            .position(|line| *line == Line::Node(picked))
    }

    fn toggle(&mut self, ix: usize, cx: &mut Context<Self>) {
        if self.tree.toggle(ix) {
            self.read(Under::Node(ix), cx);
        }

        // A cursor inside a branch that closes moves up to the branch.
        if self
            .picked
            .is_some_and(|picked| self.tree.descends(picked, ix))
        {
            self.picked = Some(ix);
        }

        self.relist();
        cx.notify();
    }

    fn collapse_all(&mut self, cx: &mut Context<Self>) {
        self.tree.collapse_all();
        self.picked = self.picked.map(|mut ix| {
            while let Some(parent) = self.tree.nodes[ix].parent {
                ix = parent;
            }
            ix
        });

        self.relist();
        cx.notify();
    }

    fn pick(&mut self, ix: usize, cx: &mut Context<Self>) {
        self.picked = Some(ix);
        if let Some(line) = self.picked_line() {
            self.scroll.scroll_to_item(line, ScrollStrategy::Center);
        }

        cx.notify();
    }

    fn show_later(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.settle = Some(cx.spawn_in(window, async move |this, cx| {
            cx.background_executor().timer(SETTLE).await;
            this.update_in(cx, |this, window, cx| this.show(window, cx))
                .ok();
        }));
    }

    /// Shows the picked node's page in an External Sources panel on the source. When the
    /// window has none, one opens beside the tree's group. The keyboard stays in the tree.
    fn show(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.settle = None;
        let Some(ix) = self.picked else {
            return;
        };

        let path = self.tree.path(ix);
        let source = self.config.source.clone();
        let state = self.state.clone();
        let focus = self.focus.clone();
        let group = self.tab_panel.clone();
        let this = cx.entity().downgrade();

        // Showing reads every panel in the window's tab groups, this one too, and reading an
        // entity inside its own update panics. So it runs once this update is over.
        window.defer(cx, move |window, cx| {
            if source_browser::show_path(&state, &source, &path, window, cx) {
                return;
            }

            // A pick while a panel is on its way is shown once it lands.
            let opening = this.upgrade().is_none_or(|this| this.read(cx).opening);
            if opening {
                return;
            }

            this.update(cx, |this, _| this.opening = true).ok();
            open_beside(group, state, source, path, window, cx);

            // The split lands on a spawned update, so the keyboard comes back after it.
            window
                .spawn(cx, async move |cx| {
                    cx.update(|window, cx| {
                        window.focus(&focus);
                        this.update(cx, |this, cx| {
                            this.opening = false;
                            if this.picked != Some(ix) {
                                this.show(window, cx);
                            }
                        })
                        .ok();
                    })
                    .ok();
                })
                .detach();
        });
    }

    fn on_key(&mut self, event: &KeyDownEvent, window: &mut Window, cx: &mut Context<Self>) {
        let keystroke = &event.keystroke;

        let lines = &self.lines;
        let moved = panel::list_nav(keystroke, self.picked_line(), lines.len(), |line| {
            matches!(lines[line], Line::Node(_))
        });
        if let Some(Line::Node(ix)) = moved.map(|line| self.lines[line]) {
            self.pick(ix, cx);
            self.show_later(window, cx);
            return;
        }

        let modifiers = &keystroke.modifiers;
        if modifiers.control || modifiers.alt || modifiers.platform || modifiers.shift {
            return;
        }

        let Some(ix) = self.picked else {
            return;
        };
        // A node read to have no children folds no further, so left goes on to its parent.
        let (open, parent) = {
            let node = &self.tree.nodes[ix];
            (node.open && node.opens(), node.parent)
        };

        match keystroke.key.as_str() {
            "right" if !open => self.toggle(ix, cx),

            "left" if open => self.toggle(ix, cx),

            "left" => {
                if let Some(parent) = parent {
                    self.pick(parent, cx);
                    self.show_later(window, cx);
                }
            }

            "enter" => self.show(window, cx),

            _ => {}
        }
    }

    fn picker(&self, cx: &mut Context<Self>) -> Div {
        let sources = plugins::live_sources();

        let body = div()
            .flex_1()
            .flex()
            .flex_col()
            .items_center()
            .justify_center()
            .gap(tokens::SPACE_SM)
            .p(tokens::SPACE_MD)
            .text_center()
            .child(div().text_lg().child(rox_i18n::t!("source-browser-pick")));

        if sources.is_empty() {
            return body.child(
                div()
                    .text_sm()
                    .text_color(palette::text_muted())
                    .child(rox_i18n::t!("source-browser-no-sources")),
            );
        }

        body.children(sources.into_iter().map(|(source, label)| {
            crate::settings::ui::small_button(
                SharedString::from(label),
                icons::GLOBE,
                false,
                cx.listener(move |this, _, _, cx| this.choose(source.clone(), cx)),
            )
        }))
    }

    /// The sources the settings page offers: the running ones, and this panel's own while its
    /// plugin is away.
    fn source_options(&self) -> Vec<(String, SharedString)> {
        let mut options: Vec<(String, SharedString)> = plugins::live_sources()
            .into_iter()
            .map(|(source, label)| (source, label.into()))
            .collect();

        let source = self.source();
        if !source.is_empty() && !options.iter().any(|(live, _)| live == source) {
            options.push((source.to_string(), self.label.clone()));
        }

        options
    }

    fn rows(
        &mut self,
        range: std::ops::Range<usize>,
        cx: &mut Context<Self>,
    ) -> Vec<Stateful<Div>> {
        range
            .filter_map(|ix| {
                let line = *self.lines.get(ix)?;
                Some(match line {
                    Line::Node(node) => self.node_row(ix, node, cx),
                    Line::Failed(node) => self.failed_row(ix, node),
                    Line::Cut(node) => self.cut_row(ix, node),
                })
            })
            .collect()
    }

    fn node_row(&self, ix: usize, node: usize, cx: &mut Context<Self>) -> Stateful<Div> {
        let at = &self.tree.nodes[node];
        let lit = self.picked == Some(node);

        let fold = div()
            .id(("source-tree-fold", ix))
            .flex_none()
            .w(px(16.))
            .h_full()
            .flex()
            .items_center()
            .justify_center()
            .text_color(palette::text_muted());
        let fold = match (&at.kids, at.opens()) {
            (Kids::Reading, _) => {
                fold.child(Spinner::new().color(palette::text_muted().into()).xsmall())
            }

            (_, true) => fold
                .child(
                    svg()
                        .path(match at.open {
                            true => icons::CHEVRON_DOWN,
                            false => icons::CHEVRON_RIGHT,
                        })
                        .size(px(12.))
                        .text_color(palette::text_muted()),
                )
                // The chevron folds without picking, so the linked panel stays put.
                .on_mouse_down(
                    MouseButton::Left,
                    cx.listener(move |this, _: &MouseDownEvent, window, cx| {
                        cx.stop_propagation();
                        window.focus(&this.focus);
                        this.toggle(node, cx);
                    }),
                ),

            (_, false) => fold,
        };

        div()
            .id(("source-tree-row", ix))
            .w_full()
            .h(palette::scaled_px(ROW_H))
            .pl(px(INDENT) * at.depth as f32 + tokens::SPACE_XS)
            .pr(tokens::SPACE_SM)
            .flex()
            .flex_row()
            .items_center()
            .gap(tokens::SPACE_XS)
            .cursor_pointer()
            .when(lit, |row| row.bg(palette::alpha(palette::accent(), 0x26)))
            .hover(|row| row.bg(palette::bg_control_hover()))
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(move |this, event: &MouseDownEvent, window, cx| {
                    window.focus(&this.focus);
                    this.pick(node, cx);

                    match event.click_count > 1 {
                        true => this.toggle(node, cx),
                        false => this.show(window, cx),
                    }
                }),
            )
            .child(fold)
            .child(
                svg()
                    .flex_none()
                    .path(source_browser::node_glyph(
                        at.target.kind,
                        at.target.collection,
                    ))
                    .size(px(12.))
                    .text_color(palette::text_muted()),
            )
            // Plugin text renders as it came, never through the translator.
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .truncate()
                    .child(SharedString::from(at.target.title.clone())),
            )
    }

    fn failed_row(&self, ix: usize, node: usize) -> Stateful<Div> {
        let reason = match &self.tree.nodes[node].kids {
            Kids::Failed(reason) => reason.clone(),
            _ => String::new(),
        };

        self.note_row(ix, node, rox_i18n::t!("source-tree-node-failed"), reason)
    }

    fn cut_row(&self, ix: usize, node: usize) -> Stateful<Div> {
        let note = rox_i18n::t!("source-tree-cut", count = TREE_CAP as u64);
        self.note_row(ix, node, note, String::new())
    }

    fn note_row(
        &self,
        ix: usize,
        node: usize,
        note: SharedString,
        detail: String,
    ) -> Stateful<Div> {
        let at = &self.tree.nodes[node];

        div()
            .id(("source-tree-row", ix))
            .w_full()
            .h(palette::scaled_px(ROW_H))
            .pl(px(INDENT) * (at.depth + 1) as f32 + tokens::SPACE_XS + px(16.))
            .pr(tokens::SPACE_SM)
            .flex()
            .flex_row()
            .items_center()
            .gap(tokens::SPACE_XS)
            .text_xs()
            .child(
                svg()
                    .flex_none()
                    .path(icons::ALERT)
                    .size(px(12.))
                    .text_color(palette::text_muted()),
            )
            .child(div().flex_none().text_color(palette::text()).child(note))
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .truncate()
                    .text_color(palette::text_muted())
                    .child(SharedString::from(detail)),
            )
    }

    fn centred(child: impl IntoElement) -> Div {
        div()
            .flex_1()
            .flex()
            .items_center()
            .justify_center()
            .p(tokens::SPACE_MD)
            .text_center()
            .text_sm()
            .text_color(palette::text_muted())
            .child(child)
    }

    fn body(&mut self, cx: &mut Context<Self>) -> Div {
        let root =
            div()
                .size_full()
                .flex()
                .flex_col()
                .bg(palette::bg_root())
                .track_focus(&self.focus)
                .key_context(panel::PANEL_NAV_CONTEXT)
                .on_key_down(cx.listener(|this, event: &KeyDownEvent, window, cx| {
                    this.on_key(event, window, cx)
                }));

        if self.source().is_empty() {
            return root.child(self.picker(cx));
        }

        self.retry_if_back(cx);

        let banner = match (self.unavailable, &self.tree.top) {
            (Some(reason), _) => Some(source_browser::unavailable_banner(reason, &self.label)),

            (None, Kids::Failed(reason)) => Some(panel::banner(
                Tone::Bad,
                rox_i18n::t!("source-browser-failed", source = self.label.to_string()),
                vec![reason.clone().into()],
            )),

            (None, _) => None,
        };
        let root =
            root.children(banner.map(|banner| div().flex_none().p(tokens::SPACE_SM).child(banner)));

        match &self.tree.top {
            Kids::Unread | Kids::Reading => {
                return root.child(Self::centred(
                    Spinner::new().color(palette::accent().into()),
                ));
            }

            Kids::Failed(_) => return root,

            Kids::Read(top) if top.is_empty() => {
                return root.child(Self::centred(rox_i18n::t!("source-browser-empty")));
            }

            Kids::Read(_) => {}
        }

        let count = self.lines.len();
        let this = cx.entity().downgrade();
        let content = div()
            .flex_1()
            .min_h_0()
            .w_full()
            .relative()
            .child(
                uniform_list("source-tree-rows", count, move |range, _, cx| {
                    this.upgrade()
                        .map(|this| this.update(cx, |this, cx| this.rows(range, cx)))
                        .unwrap_or_default()
                })
                .track_scroll(self.scroll.clone())
                .size_full(),
            )
            .child(crate::panel::list_fades(&self.scroll))
            .child(
                div()
                    .absolute()
                    .inset_0()
                    .child(Scrollbar::vertical(&self.scroll)),
            );

        let weak = cx.entity().downgrade();
        root.child(content.context_menu(move |menu, window, cx| {
            let Some(this) = weak.upgrade() else {
                return menu;
            };
            this.update(cx, |this, cx| this.dropdown_menu(menu, window, cx))
        }))
    }
}

impl PanelSettings for SourceTreePanel {
    fn state(&self) -> AppState {
        self.state.clone()
    }

    fn chrome(&self) -> &PanelChrome {
        &self.config.chrome
    }

    fn chrome_mut(&mut self) -> &mut PanelChrome {
        &mut self.config.chrome
    }

    fn set_custom_title(&mut self, title: Option<String>, cx: &mut Context<Self>) {
        self.config.chrome.title = title;
        panel::refresh_tab_panel(&self.tab_panel, cx);
        cx.notify();
    }

    fn pages(&self) -> &'static [(&'static str, &'static str)] {
        &[("Content", icons::LAYOUT_DASHBOARD)]
    }

    fn page_body(
        &mut self,
        _page: &'static str,
        q: &Query,
        _window: &mut Window,
        cx: &mut Context<Self>,
    ) -> PageBody {
        let options = self.source_options();
        let current = self.config.source.clone();

        PageBody::new().section(Section::bare(q, |rows| {
            rows.keyed(
                "source-tree-source",
                &["source", "plugin"],
                panel::picker(
                    "source-tree-source",
                    current,
                    options,
                    false,
                    |this: &mut Self, source, cx| this.choose(source, cx),
                    cx,
                ),
            )
        }))
    }
}

impl EventEmitter<PanelEvent> for SourceTreePanel {}

impl Focusable for SourceTreePanel {
    fn focus_handle(&self, _cx: &App) -> FocusHandle {
        self.focus.clone()
    }
}

impl Panel for SourceTreePanel {
    fn panel_name(&self) -> &'static str {
        "source tree"
    }

    rox_panel_api::opens_settings!();

    fn title(&mut self, _window: &mut Window, _cx: &mut Context<Self>) -> impl IntoElement {
        let default = match self.source().is_empty() {
            true => rox_i18n::t!("panel-title-source-tree"),
            false => rox_i18n::t!("source-tree-title", source = self.label.to_string()),
        };

        panel::title_text(self.config.chrome.title.as_deref(), default)
    }

    rox_panel_api::chrome_panel!();

    fn inner_padding(&self, _cx: &App) -> bool {
        false
    }

    fn min_size(&self, _cx: &App) -> gpui::Size<gpui::Pixels> {
        crate::panel::chrome_min_size(
            &self.config.chrome,
            gpui::size(
                rox_dock::resizable::PANEL_MIN_SIZE,
                rox_dock::resizable::PANEL_MIN_SIZE,
            ),
        )
    }

    fn on_added_to(
        &mut self,
        tab_panel: WeakEntity<TabPanel>,
        _window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.tab_panel = Some(tab_panel.clone());
        self.state
            .tab_hosts
            .update(cx, |hosts, _| hosts.report(tab_panel));
    }

    fn on_removed(&mut self, _window: &mut Window, _cx: &mut Context<Self>) {
        self.tab_panel = None;
    }

    fn dropdown_menu(
        &mut self,
        menu: PopupMenu,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> PopupMenu {
        let weak = cx.entity().downgrade();
        let menu = menu.item(
            PopupMenuItem::new(rox_i18n::t!("source-tree-reload"))
                .icon(Icon::default().path(icons::REFRESH_CW))
                .disabled(self.source().is_empty())
                .on_click(move |_, _, cx| {
                    weak.update(cx, |this, cx| this.load(cx)).ok();
                }),
        );

        let weak = cx.entity().downgrade();
        let menu = menu
            .item(
                PopupMenuItem::new(rox_i18n::t!("folder-tree-collapse-all"))
                    .icon(Icon::default().path(icons::MINIMIZE))
                    .disabled(!self.tree.nodes.iter().any(|node| node.open))
                    .on_click(move |_, _, cx| {
                        weak.update(cx, |this, cx| this.collapse_all(cx)).ok();
                    }),
            )
            .separator();

        let menu = panel_settings::rename_item(
            menu,
            &cx.entity(),
            self,
            self.tab_panel.clone(),
            window,
            cx,
        );
        let menu = panel_settings::settings_item(menu, &cx.entity(), cx);
        let menu = panel::duplicate_item(
            menu,
            &cx.entity(),
            self.tab_panel.clone(),
            |this, window, cx| {
                let (state, config) = {
                    let panel = this.read(cx);
                    (panel.state.clone(), panel.config.clone())
                };
                SourceTreePanel::new(state, config, window, cx)
            },
        );
        panel::popout_item(
            menu,
            &cx.entity(),
            self.tab_panel.clone(),
            self.state.clone(),
            window,
        )
    }
}

impl gpui::Render for SourceTreePanel {
    fn render(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let chrome = self.config.chrome.clone();
        panel::themed(&chrome, || self.body(cx))
    }
}

#[cfg(test)]
mod tests;
