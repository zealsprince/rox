use std::cell::Cell;
use std::rc::Rc;

use gpui::{
    AnyElement, App, Context, Div, ElementId, FocusHandle, FontWeight, Global, Interactivity,
    KeyDownEvent, MouseButton, Pixels, Rgba, ScrollAnchor, ScrollHandle, SharedString, Stateful,
    StyleRefinement, Window, canvas, div, fill, linear_color_stop, linear_gradient, prelude::*, px,
    relative, rems, svg,
};
use gpui_component::button::{Button, ButtonVariants as _};
use gpui_component::menu::{DropdownMenu as _, PopupMenuItem};
use gpui_component::scroll::{Scrollbar, ScrollbarShow};
use gpui_component::{Icon, Selectable, Sizable as _};

use rox_design::assets::{builtin_icons, icons};
use rox_design::palette::{self, ROLES, Side, Sides};
use rox_design::tokens;

/// Not gpui's `ClickEvent`: these controls take no ids, and same-named buttons would share gpui's
/// click state.
pub struct Press;

pub type OnPress = Rc<dyn Fn(&Press, &mut Window, &mut App)>;

use crate as panel;
use crate::ScrubState;

pub fn checkbox(on: bool) -> Div {
    div()
        .size(px(16.))
        .flex_none()
        .flex()
        .items_center()
        .justify_center()
        .rounded(tokens::RADIUS)
        .border_1()
        .border_color(if on {
            palette::accent()
        } else {
            palette::border()
        })
        .bg(if on {
            palette::accent()
        } else {
            palette::bg_control()
        })
        .when(on, |d| {
            d.child(
                svg()
                    .path(icons::CHECK)
                    .size(px(11.))
                    .text_color(palette::text_on_accent()),
            )
        })
}

pub const SIDEBAR_W: Pixels = px(160.);

pub const COLOR_CELL_MIN_W: Pixels = px(150.);

pub const SECTION_GAP: Pixels = px(20.);

/// Between one setting and the next, well over the space inside either.
const ROW_GAP: Pixels = px(16.);

/// Between one section's island and the next.
pub const ISLAND_GAP: Pixels = px(12.);

pub const MIN_SIZE: gpui::Size<Pixels> = gpui::Size {
    width: px(560.),
    height: px(400.),
};

/// The room a page's rows have beside a sidebar drawn `sidebar_w` wide.
pub fn page_width(sidebar_w: Pixels, window: &Window) -> Pixels {
    window.viewport_size().width - sidebar_w - tokens::SPACE_MD * 2.
}

/// How many color cells fit side by side on a page `page_w` wide.
pub fn grid_columns(page_w: Pixels) -> usize {
    usize::clamp((page_w / COLOR_CELL_MIN_W) as usize, 2, 4)
}

pub fn sidebar() -> Div {
    div()
        .w(SIDEBAR_W)
        .flex_none()
        .flex()
        .flex_col()
        .gap(tokens::SPACE_XS)
        .p(tokens::SPACE_SM)
        .bg(palette::bg_panel())
        .border_r_1()
        .border_color(palette::border())
}

pub fn nav_scroll(
    id: impl Into<ElementId>,
    scroll: &ScrollHandle,
    build: impl FnOnce(Stateful<Div>) -> Stateful<Div>,
) -> Div {
    div()
        .flex_1()
        .min_h_0()
        .relative()
        .child(build(
            div()
                .id(id)
                .size_full()
                .flex()
                .flex_col()
                .gap(tokens::SPACE_XS)
                .overflow_y_scroll()
                .track_scroll(scroll),
        ))
        .child(more_rows(scroll, Side::Top))
        .child(more_rows(scroll, Side::Bottom))
        .child(
            div()
                .absolute()
                .inset_0()
                .child(Scrollbar::vertical(scroll)),
        )
}

const MORE_ROWS_H: Pixels = px(32.);

/// Fades a sidebar list into its background at its top or bottom while rows are hidden past it.
/// The fade thins out over the last stretch of the scroll.
fn more_rows(scroll: &ScrollHandle, side: Side) -> impl IntoElement {
    let scroll = scroll.clone();
    let ground = palette::bg_panel();
    let top = side == Side::Top;

    canvas(
        |_, _, _| {},
        move |bounds, _, window, _| {
            let above = -scroll.offset().y;
            let hidden = match top {
                true => above,
                false => scroll.max_offset().height - above,
            };
            let strength = (hidden / MORE_ROWS_H).clamp(0., 1.);
            if strength <= 0. {
                return;
            }

            window.paint_quad(fill(
                bounds,
                linear_gradient(
                    if top { 0. } else { 180. },
                    linear_color_stop(palette::alpha(ground, 0), 0.),
                    linear_color_stop(palette::alpha(ground, (255. * strength) as u8), 1.),
                ),
            ));
        },
    )
    .absolute()
    .left_0()
    .right_0()
    .map(|d| if top { d.top_0() } else { d.bottom_0() })
    .h(MORE_ROWS_H)
}

pub fn nav_item<P: 'static>(
    label: impl Into<SharedString>,
    icon: &'static str,
    picked: bool,
    on_pick: impl Fn(&mut P, &mut Window, &mut Context<P>) + 'static,
    cx: &mut Context<P>,
) -> NavRow {
    nav_row(label, icon, picked, false, on_pick, cx)
}

/// A row under a nav item: indented to the item's label, with no icon of its own.
pub fn nav_child<P: 'static>(
    label: impl Into<SharedString>,
    picked: bool,
    on_pick: impl Fn(&mut P, &mut Window, &mut Context<P>) + 'static,
    cx: &mut Context<P>,
) -> NavRow {
    let mut row = nav_row(label, "", picked, !picked, on_pick, cx);
    row.id = ElementId::Name(format!("nav-child:{}", row.label).into());
    row.icon = None;
    row.base = row.base.pl(tokens::SPACE_MD + px(14.) + tokens::SPACE_SM);
    row
}

fn nav_row<P: 'static>(
    label: impl Into<SharedString>,
    icon: &'static str,
    picked: bool,
    quiet: bool,
    on_pick: impl Fn(&mut P, &mut Window, &mut Context<P>) + 'static,
    cx: &mut Context<P>,
) -> NavRow {
    let label = label.into();
    NavRow {
        id: ElementId::Name(format!("nav:{label}").into()),
        base: div()
            .px(tokens::SPACE_MD)
            .py(tokens::SPACE_XS)
            .rounded(tokens::RADIUS)
            .flex()
            .flex_row()
            .items_center()
            .gap(tokens::SPACE_SM)
            .cursor_pointer()
            .when(picked, |d| d.bg(palette::bg_control_active()))
            .when(quiet, |d| d.text_color(palette::text_muted())),
        label,
        icon: Some(icon),
        fold: None,
        picked,
        quiet,
        on_pick: Rc::new(cx.listener(move |this, _, window, cx| on_pick(this, window, cx))),
    }
}

#[derive(IntoElement)]
pub struct NavRow {
    id: ElementId,
    base: Div,
    label: SharedString,
    icon: Option<&'static str>,
    /// Whether the rows under this one are shown, for a row that has some.
    fold: Option<bool>,
    picked: bool,
    quiet: bool,
    on_pick: OnPress,
}

impl Styled for NavRow {
    fn style(&mut self) -> &mut StyleRefinement {
        self.base.style()
    }
}

impl InteractiveElement for NavRow {
    fn interactivity(&mut self) -> &mut Interactivity {
        self.base.interactivity()
    }
}

impl RenderOnce for NavRow {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let ink = if self.quiet {
            palette::text_muted()
        } else {
            palette::text()
        };
        let focus = control_focus(self.id.clone(), window, cx);
        let focused = focus.is_focused(window);
        let picked = self.picked;
        let base = self
            .base
            .key_context(CONTROL_CONTEXT)
            .track_focus(&focus.tab_index(0).tab_stop(true))
            .when(!picked, |d| d.hover(|d| d.bg(palette::bg_menu_hover())));
        pressable(base, self.on_pick)
            .children(
                self.icon
                    .map(|icon| svg().path(icon).size(px(14.)).flex_none().text_color(ink)),
            )
            .child(div().flex_1().min_w_0().child(self.label))
            .children(self.fold.map(|open| {
                svg()
                    .path(match open {
                        true => icons::CHEVRON_DOWN,
                        false => icons::CHEVRON_RIGHT,
                    })
                    .size(FOLD_W)
                    .flex_none()
                    .text_color(palette::text_muted())
            }))
            .children(focus_ring(focused, tokens::RADIUS, cx))
    }
}

/// The arrow at the end of a nav row that folds.
pub const FOLD_W: Pixels = px(12.);

/// A top row of a nav tree, ending in an arrow when it has children to fold.
pub fn tree_item<P: 'static>(
    label: impl Into<SharedString>,
    icon: &'static str,
    open: Option<bool>,
    picked: bool,
    on_pick: impl Fn(&mut P, &mut Window, &mut Context<P>) + 'static,
    cx: &mut Context<P>,
) -> NavRow {
    let mut row = nav_row(label, icon, picked, false, on_pick, cx);
    row.fold = open;
    row
}

/// A row under a tree item, hung off a guide line that drops from the item's icon.
pub fn tree_child<P: 'static>(
    label: impl Into<SharedString>,
    picked: bool,
    on_pick: impl Fn(&mut P, &mut Window, &mut Context<P>) + 'static,
    cx: &mut Context<P>,
) -> Div {
    let row = nav_child(label, picked, on_pick, cx)
        .flex_1()
        .pl(tokens::SPACE_SM);

    div()
        .flex()
        .flex_row()
        .flex_none()
        .pl(tokens::SPACE_MD + px(7.))
        .child(
            // Reaches over the gap to the row above, so the pieces read as one line.
            div().relative().flex_none().w(px(1.)).child(
                div()
                    .absolute()
                    .top(-tokens::SPACE_XS)
                    .bottom_0()
                    .w_full()
                    .bg(palette::border()),
            ),
        )
        .child(div().flex_1().pl(px(6.)).flex().child(row))
}

pub fn nav_divider() -> Div {
    div()
        .mx(tokens::SPACE_MD)
        .my(tokens::SPACE_XS)
        .h(px(1.))
        .flex_none()
        .bg(palette::border())
}

pub fn header(label: impl Into<SharedString>) -> Div {
    div()
        .pt(tokens::SPACE_SM)
        .text_xs()
        .text_color(palette::text_muted())
        .child(label.into())
}

pub fn chord(key: &str) -> SharedString {
    let lead = match cfg!(target_os = "macos") {
        true => rox_i18n::t!("keymap-mod-cmd"),
        false => rox_i18n::t!("keymap-mod-ctrl"),
    };

    let rest: Vec<String> = key
        .split('+')
        .map(|part| match part {
            "Enter" => rox_i18n::t!("hint-key-enter").to_string(),
            "Shift" => rox_i18n::t!("keymap-mod-shift").to_string(),
            part => part.to_string(),
        })
        .collect();

    format!("{lead}+{}", rest.join("+")).into()
}

pub enum Seg {
    Text(SharedString),
    Key(SharedString),
}

pub fn kbd(label: SharedString) -> Div {
    div()
        .flex_none()
        .px(px(5.))
        .rounded(px(4.))
        .border_1()
        .border_color(palette::border())
        .bg(palette::bg_control())
        .text_xs()
        .text_color(palette::text())
        .child(label)
}

pub fn kbd_line(segs: impl IntoIterator<Item = Seg>) -> Div {
    div()
        .flex()
        .flex_row()
        .flex_wrap()
        .items_center()
        .gap_x(px(4.))
        .gap_y(px(4.))
        .text_color(palette::text_muted())
        .children(segs.into_iter().flat_map(|seg| {
            match seg {
                Seg::Text(text) => text
                    .split_whitespace()
                    .map(|word| div().child(word.to_string()))
                    .collect(),
                Seg::Key(label) => vec![kbd(label)],
            }
        }))
}

pub fn section(
    label: impl Into<SharedString>,
    trailing: Option<AnyElement>,
    body: impl IntoElement,
) -> Stateful<Div> {
    section_with_icon(None, label, trailing, body)
}

pub fn section_with_control(
    label: impl Into<SharedString>,
    control: AnyElement,
    trailing: Option<AnyElement>,
    body: impl IntoElement,
) -> Stateful<Div> {
    build_section(None, label, Some(control), trailing, body, None)
}

pub fn section_with_icon(
    icon: Option<&'static str>,
    label: impl Into<SharedString>,
    trailing: Option<AnyElement>,
    body: impl IntoElement,
) -> Stateful<Div> {
    build_section(icon, label, None, trailing, body, None)
}

/// `lit` is set for a section on a settings card, which has no rule under its heading.
fn build_section(
    icon: Option<&'static str>,
    label: impl Into<SharedString>,
    control: Option<AnyElement>,
    trailing: Option<AnyElement>,
    body: impl IntoElement,
    lit: Option<Lit>,
) -> Stateful<Div> {
    let label = label.into();
    let ruled = lit.is_none();
    div()
        .id(ElementId::Name(label.clone()))
        .flex()
        .flex_col()
        .gap(tokens::SPACE_SM)
        .child(
            div()
                .flex()
                .flex_row()
                .flex_wrap()
                .items_center()
                .gap_y(px(2.))
                .when(ruled, |d| {
                    d.pb(tokens::SPACE_XS)
                        .border_b_1()
                        .border_color(palette::border())
                })
                .child(SectionTitle {
                    icon,
                    label,
                    control,
                    lit,
                })
                .when_some(trailing, |d, trailing| {
                    d.child(
                        div()
                            .flex()
                            .flex_row()
                            .justify_end()
                            .flex_grow()
                            .flex_shrink()
                            .min_w_0()
                            .child(trailing),
                    )
                }),
        )
        .child(body)
}

/// A group's title over its rows, with a rule between one row and the next.
fn list(group: Group) -> Div {
    let last = group.rows.len().saturating_sub(1);
    let titled = group.title.is_some();
    let rows = group.rows.into_iter().enumerate().map(|(at, row)| {
        div()
            .when(at == 0 && titled, |d| d.pt(tokens::SPACE_SM))
            .when(at > 0, |d| {
                d.pt(tokens::SPACE_MD)
                    .border_t_1()
                    .border_color(palette::alpha(palette::border(), 0x80))
            })
            .when(at < last, |d| d.pb(tokens::SPACE_MD))
            .child(row)
    });

    div()
        .flex()
        .flex_col()
        .when_some(group.title, |d, title| {
            d.child(
                div()
                    .text_size(rems(0.875))
                    .font_weight(FontWeight::BOLD)
                    .text_color(palette::text_muted())
                    .child(title),
            )
        })
        .children(rows)
}

pub struct Query {
    terms: Vec<String>,
    listed: bool,
}

impl Query {
    pub fn parse(text: &str) -> Self {
        Self {
            terms: text.split_whitespace().map(rox_i18n::fold).collect(),
            listed: false,
        }
    }

    /// Draws titled sections as a flat list, with a rule between one row and the next.
    pub fn listed(mut self) -> Self {
        self.listed = true;
        self
    }

    pub fn active(&self) -> bool {
        !self.terms.is_empty()
    }

    fn hits(&self, texts: &[&str]) -> bool {
        let folded: Vec<String> = texts.iter().map(|text| rox_i18n::fold(text)).collect();
        self.terms
            .iter()
            .all(|term| folded.iter().any(|text| text.contains(term.as_str())))
    }
}

/// One section of a page: its title, `None` for a bare one, and what it draws.
struct Part {
    lit: Lit,
    label: Option<SharedString>,
    name: Option<&'static str>,
    body: AnyElement,
}

/// Search builds every page each keystroke, so page builders must stay pure reads.
pub struct PageBody {
    sections: Vec<Part>,
    hits: usize,
}

impl PageBody {
    #[allow(clippy::new_without_default)]
    pub fn new() -> Self {
        Self {
            sections: Vec::new(),
            hits: 0,
        }
    }

    pub fn section(mut self, section: Section) -> Self {
        if let Some(body) = section.body {
            self.sections.push(Part {
                lit: section.lit,
                label: section.label,
                name: section.name,
                body,
            });
            self.hits += section.hits;
        }
        self
    }

    pub fn when(self, condition: bool, then: impl FnOnce(Self) -> Self) -> Self {
        if condition { then(self) } else { self }
    }

    pub fn hits(&self) -> usize {
        self.hits
    }

    /// The titles of the sections on the page, in the order they draw.
    pub fn titles(&self) -> Vec<SharedString> {
        self.sections
            .iter()
            .filter_map(|part| part.label.clone())
            .collect()
    }

    /// The title of the section a window can be asked to open at by `name`.
    pub fn title_of(&self, name: &str) -> Option<SharedString> {
        self.sections
            .iter()
            .find(|part| part.name == Some(name))
            .and_then(|part| part.label.clone())
    }

    /// Each section on its own island, so a scroll handle tracking their parent can address
    /// them. The title of the one named `current` is lit, unless it's the only one.
    pub fn into_sections(self, current: Option<&SharedString>) -> Vec<AnyElement> {
        let current = current.filter(|_| self.sections.len() > 1);

        self.sections
            .into_iter()
            .map(|part| {
                // The title reads this when it draws, which is after this.
                part.lit
                    .set(current.is_some() && part.label.as_ref() == current);
                match part.label {
                    Some(_) => island(part.body).into_any_element(),
                    None => part.body,
                }
            })
            .collect()
    }

    /// Where the section titled `title` draws among the page's sections.
    pub fn index_of(&self, title: &SharedString) -> Option<usize> {
        self.sections
            .iter()
            .position(|part| part.label.as_ref() == Some(title))
    }

    pub fn element(self) -> AnyElement {
        div()
            .flex()
            .flex_col()
            .gap(ISLAND_GAP)
            .children(self.into_sections(None))
            .into_any_element()
    }
}

/// Set on the section a page is at, to light its title.
type Lit = Rc<Cell<bool>>;

#[derive(IntoElement)]
struct SectionTitle {
    icon: Option<&'static str>,
    label: SharedString,
    control: Option<AnyElement>,
    lit: Option<Lit>,
}

impl RenderOnce for SectionTitle {
    fn render(self, _: &mut Window, _: &mut App) -> impl IntoElement {
        // On a settings card the title is a heading, and the icon shows which section is
        // current. Elsewhere it's a quiet line over a rule.
        let card = self.lit.is_some();
        let lit = self.lit.is_some_and(|lit| lit.get());
        let ink = if lit {
            palette::text()
        } else {
            palette::text_muted()
        };
        let icon_size = if card { px(16.) } else { px(12.) };

        div()
            .flex()
            .flex_row()
            .items_center()
            .gap(if card {
                tokens::SPACE_SM
            } else {
                tokens::SPACE_XS
            })
            .mr(tokens::SPACE_SM)
            .map(|d| match card {
                true => d
                    .text_size(rems(1.))
                    .font_weight(FontWeight::BOLD)
                    .text_color(palette::text()),
                false => d.text_xs().text_color(palette::text_muted()),
            })
            .when_some(self.icon, |d, icon| {
                d.child(svg().path(icon).size(icon_size).flex_none().text_color(ink))
            })
            .child(self.label)
            .when_some(self.control, |d, control| d.child(control))
    }
}

/// The card a titled section sits on.
fn island(body: AnyElement) -> Div {
    div()
        .p(tokens::SPACE_MD)
        .rounded(tokens::RADIUS)
        .border_1()
        .border_color(palette::alpha(palette::border(), 0x80))
        .bg(palette::alpha(palette::text(), 0x07))
        .child(body)
}

pub struct Section {
    lit: Lit,
    body: Option<AnyElement>,
    hits: usize,
    name: Option<&'static str>,
    label: Option<SharedString>,
}

impl Section {
    pub fn new(
        q: &Query,
        icon: &'static str,
        label: impl Into<SharedString>,
        trailing: Option<AnyElement>,
        build: impl FnOnce(Rows) -> Rows,
    ) -> Self {
        let label = label.into();
        let all = !q.active() || q.hits(&[label.as_ref()]);
        let rows = build(Rows::new(q, all));
        let hits = rows.hits;
        if hits == 0 {
            return Self::empty();
        }

        let body = rows.into_body(q.listed);
        let lit = Lit::default();
        let section = build_section(
            Some(icon),
            label.clone(),
            None,
            trailing,
            body,
            Some(lit.clone()),
        );

        Self {
            lit,
            body: Some(section.into_any_element()),
            hits,
            name: None,
            label: Some(label),
        }
    }

    pub fn bare(q: &Query, build: impl FnOnce(Rows) -> Rows) -> Self {
        let rows = build(Rows::new(q, !q.active()));
        if rows.hits == 0 {
            return Self::empty();
        }

        let hits = rows.hits;

        Self {
            lit: Lit::default(),
            body: Some(rows.into_body(false).into_any_element()),
            hits,
            name: None,
            label: None,
        }
    }

    fn empty() -> Self {
        Self {
            lit: Lit::default(),
            body: None,
            hits: 0,
            name: None,
            label: None,
        }
    }

    /// Gives the section a name a window can be asked to open at.
    pub fn named(mut self, name: &'static str) -> Self {
        self.name = Some(name);
        self
    }

    pub fn name(&self) -> Option<&'static str> {
        self.name
    }

    /// Has `anchor` follow where the section is drawn, so the page can scroll to it.
    pub fn anchored(mut self, anchor: ScrollAnchor) -> Self {
        let id = self.name.unwrap_or("section");

        self.body = self.body.map(|body| {
            div()
                .id(id)
                .anchor_scroll(Some(anchor))
                .child(body)
                .into_any_element()
        });
        self
    }
}

pub struct Rows<'a> {
    q: &'a Query,
    all: bool,
    groups: Vec<Group>,
    hits: usize,
}

/// Rows that belong together, under a title of their own when they have one.
#[derive(Default)]
struct Group {
    title: Option<SharedString>,
    rows: Vec<AnyElement>,
}

impl<'a> Rows<'a> {
    fn new(q: &'a Query, all: bool) -> Self {
        Self {
            q,
            all,
            groups: vec![Group::default()],
            hits: 0,
        }
    }

    /// Starts a group titled by `key`. One that ends up with no rows draws nothing.
    pub fn group(mut self, key: &'static str) -> Self {
        self.groups.push(Group {
            title: Some(rox_i18n::t!(key)),
            rows: Vec::new(),
        });
        self
    }

    /// Starts an untitled group, to set what follows apart.
    pub fn split(mut self) -> Self {
        self.groups.push(Group::default());
        self
    }

    fn push(&mut self, row: impl IntoElement) {
        if let Some(group) = self.groups.last_mut() {
            group.rows.push(row.into_any_element());
        }
    }

    fn into_body(self, listed: bool) -> Div {
        let groups = self.groups.into_iter().filter(|g| !g.rows.is_empty());
        if !listed {
            return div()
                .flex()
                .flex_col()
                .gap(ROW_GAP)
                .children(groups.flat_map(|group| group.rows));
        }

        div()
            .flex()
            .flex_col()
            .gap(SECTION_GAP)
            .children(groups.map(list))
    }

    pub fn row(
        mut self,
        label: impl Into<SharedString>,
        description: Option<SharedString>,
        control: impl IntoElement + 'static,
    ) -> Self {
        let label = label.into();
        if self.keep(&[], &label, description.as_ref().map(|d| d.as_ref())) {
            self.push(crate::setting_row_dyn(label, description, control));
            self.hits += 1;
        }
        self
    }

    /// A row whose control drops under its label when the two don't fit side by side.
    pub fn row_wrap(
        mut self,
        label: impl Into<SharedString>,
        description: Option<SharedString>,
        control: impl IntoElement + 'static,
    ) -> Self {
        let label = label.into();
        if self.keep(&[], &label, description.as_ref().map(|d| d.as_ref())) {
            self.push(crate::setting_row_wrap(label, description, control));
            self.hits += 1;
        }
        self
    }

    pub fn keyed(
        mut self,
        key: &'static str,
        keywords: &[&str],
        control: impl IntoElement + 'static,
    ) -> Self {
        if let Some((label, description)) = self.keep_key(key, keywords) {
            self.push(crate::setting_row_dyn(label, description, control));
            self.hits += 1;
        }
        self
    }

    /// `keyed` with notes under the row. The two show together, and a word from either finds both.
    pub fn keyed_noted(
        mut self,
        key: &'static str,
        keywords: &[&str],
        control: impl IntoElement + 'static,
        notes: Vec<SharedString>,
        draw: impl FnOnce(Vec<SharedString>) -> AnyElement,
    ) -> Self {
        let mut terms = keywords.to_vec();
        terms.extend(notes.iter().map(|note| note.as_ref()));

        if let Some((label, description)) = self.keep_key(key, &terms) {
            let row = crate::setting_row_dyn(label, description, control);
            self.hits += 1;

            // One entry, so a list draws no rule between a row and its note.
            if notes.is_empty() {
                self.push(row);
            } else {
                self.push(
                    div()
                        .flex()
                        .flex_col()
                        .gap(ROW_GAP)
                        .child(row)
                        .child(draw(notes)),
                );
            }
        }
        self
    }

    pub fn block(
        mut self,
        key: &'static str,
        keywords: &[&str],
        control: impl IntoElement,
    ) -> Self {
        if let Some((label, description)) = self.keep_key(key, keywords) {
            self.push(crate::setting_block(label, description, None, control));
            self.hits += 1;
        }
        self
    }

    pub fn labelled(
        mut self,
        label: &str,
        keywords: &[&str],
        build: impl FnOnce() -> AnyElement,
    ) -> Self {
        if self.keep(keywords, label, None) {
            self.push(build());
            self.hits += 1;
        }
        self
    }

    /// [`Rows::row_dyn`] with its text left on the page.
    pub fn noted(
        mut self,
        keywords: &[&str],
        label: impl Into<SharedString>,
        note: Option<SharedString>,
        control: impl IntoElement + 'static,
    ) -> Self {
        let label = label.into();
        if self.keep(keywords, &label, note.as_ref().map(|d| d.as_ref())) {
            self.push(crate::setting_row_noted(label, note, control));
            self.hits += 1;
        }
        self
    }

    /// `labelled` for a row that shows a description, so a word from it finds the row too.
    pub fn described(
        mut self,
        label: &str,
        description: &str,
        keywords: &[&str],
        build: impl FnOnce() -> AnyElement,
    ) -> Self {
        if self.keep(keywords, label, Some(description)) {
            self.push(build());
            self.hits += 1;
        }
        self
    }

    pub fn row_dyn(
        mut self,
        keywords: &[&str],
        label: impl Into<SharedString>,
        description: Option<SharedString>,
        control: impl IntoElement + 'static,
    ) -> Self {
        let label = label.into();
        if self.keep(keywords, &label, description.as_ref().map(|d| d.as_ref())) {
            self.push(crate::setting_row_dyn(label, description, control));
            self.hits += 1;
        }
        self
    }

    pub fn custom(mut self, keywords: &[&str], build: impl FnOnce() -> AnyElement) -> Self {
        if self.all || self.q.hits(keywords) {
            self.push(build());
            self.hits += 1;
        }
        self
    }

    pub fn when(self, condition: bool, then: impl FnOnce(Self) -> Self) -> Self {
        if condition { then(self) } else { self }
    }

    pub fn when_some<T>(self, value: Option<T>, then: impl FnOnce(Self, T) -> Self) -> Self {
        match value {
            Some(value) => then(self, value),
            None => self,
        }
    }

    fn keep_key(
        &self,
        key: &'static str,
        keywords: &[&str],
    ) -> Option<(SharedString, Option<SharedString>)> {
        let label = rox_i18n::t!(key);
        let description = rox_i18n::try_translate(&format!("{key}.description"));
        let local = rox_i18n::try_translate(&format!("{key}.keywords"));
        let mut terms: Vec<&str> = keywords.to_vec();
        if let Some(local) = local.as_deref() {
            terms.extend(local.split_whitespace());
        }

        self.keep(&terms, &label, description.as_ref().map(|d| d.as_ref()))
            .then_some((label, description))
    }

    fn keep(&self, keywords: &[&str], label: &str, description: Option<&str>) -> bool {
        if self.all {
            return true;
        }
        let mut texts = Vec::with_capacity(keywords.len() + 2);
        texts.push(label);
        if let Some(description) = description {
            texts.push(description);
        }
        texts.extend_from_slice(keywords);
        self.q.hits(&texts)
    }
}

pub fn block_header(label: impl IntoElement, trailing: impl IntoElement) -> Div {
    div()
        .flex()
        .flex_row()
        .items_center()
        .justify_between()
        .gap(tokens::SPACE_MD)
        .pb(tokens::SPACE_XS)
        .border_b_1()
        .border_color(palette::alpha(palette::border(), 0x80))
        .child(label)
        .child(trailing)
}

pub fn nested(body: impl IntoElement) -> Div {
    div()
        .flex()
        .flex_row()
        .gap(tokens::SPACE_SM)
        .pt(tokens::SPACE_XS)
        .child(
            div()
                .flex_none()
                .w(px(2.))
                .rounded_full()
                .bg(palette::alpha(palette::accent(), 0x55)),
        )
        .child(div().flex_1().min_w_0().child(body))
}

/// Chain `.tab_index(0).tab_stop(true)` before `track_focus`: the index alone inserts the handle
/// but Tab skips it. Two controls under the same name share a handle.
pub fn control_focus(id: impl Into<ElementId>, window: &mut Window, cx: &mut App) -> FocusHandle {
    window
        .use_keyed_state(id.into(), cx, |_, cx| cx.focus_handle())
        .read(cx)
        .clone()
}

pub const CONTROL_CONTEXT: &str = "FocusedControl";

/// The keys are taken here because gpui's keyboard click needs an id; see [`Press`].
pub(crate) fn pressable<E: InteractiveElement>(element: E, on_press: OnPress) -> E {
    let keys = on_press.clone();
    element
        .on_mouse_down(MouseButton::Left, move |_, window, cx| {
            note_pointer_press(cx);
            on_press(&Press, window, cx)
        })
        .on_key_down(move |event: &KeyDownEvent, window, cx| {
            if event.keystroke.modifiers.modified() {
                return;
            }
            if matches!(event.keystroke.key.as_str(), "enter" | "space") {
                keys(&Press, window, cx);
                cx.stop_propagation();
            }
        })
}

// Enter and Space are swallowed, not passed on: a key on this button must mean nothing anywhere.
fn pointer_only<E: InteractiveElement>(element: E, on_press: OnPress) -> E {
    element
        .on_mouse_down(MouseButton::Left, move |_, window, cx| {
            note_pointer_press(cx);
            on_press(&Press, window, cx)
        })
        .on_key_down(|event: &KeyDownEvent, _, cx| {
            if event.keystroke.modifiers.modified() {
                return;
            }
            if matches!(event.keystroke.key.as_str(), "enter" | "space") {
                cx.stop_propagation();
            }
        })
}

struct FocusVisible(bool);

impl Global for FocusVisible {}

pub fn init(cx: &mut App) {
    cx.set_global(FocusVisible(true));
    cx.intercept_keystrokes(|_, _, cx| cx.set_global(FocusVisible(true)))
        .detach();
}

pub fn focus_visible(cx: &App) -> bool {
    cx.try_global::<FocusVisible>().map(|v| v.0).unwrap_or(true)
}

pub fn note_pointer_press(cx: &mut App) {
    cx.set_global(FocusVisible(false));
}

pub fn focus_ring(focused: bool, radius: Pixels, cx: &App) -> Option<Div> {
    (focused && focus_visible(cx)).then(|| {
        div()
            .absolute()
            .flex_none()
            .inset(-RING)
            .border(RING)
            .rounded(radius + RING)
            .border_color(palette::alpha(palette::accent(), 0xaa))
    })
}

/// The line high contrast draws around a control, laid over it so the control keeps its size.
pub fn control_edge(radius: Pixels) -> Option<Div> {
    palette::control_edge().map(|edge| {
        div()
            .absolute()
            .inset_0()
            .border_1()
            .rounded(radius)
            .border_color(edge)
    })
}

const RING: Pixels = px(1.5);

pub fn small_button(
    label: impl Into<SharedString>,
    icon: &'static str,
    inert: bool,
    on_click: impl Fn(&Press, &mut Window, &mut App) + 'static,
) -> SmallButton {
    small_button_with(label.into(), icon, inert, Rc::new(on_click))
}

// The body stays out of the generic wrapper, so each closure type that calls
// small_button doesn't get its own copy of it.
fn small_button_with(
    label: SharedString,
    icon: &'static str,
    inert: bool,
    on_click: OnPress,
) -> SmallButton {
    SmallButton {
        id: ElementId::Name(format!("{label}:{icon}").into()),
        base: div()
            .flex()
            .flex_row()
            .flex_none()
            .items_center()
            .gap(tokens::SPACE_XS)
            .px(tokens::SPACE_SM)
            .py(px(2.))
            .text_xs()
            .rounded(tokens::RADIUS)
            .bg(palette::bg_control())
            .when(inert, |d| d.opacity(0.5)),
        label,
        icon,
        inert,
        shrinks: false,
        on_click,
    }
}

#[derive(IntoElement)]
pub struct SmallButton {
    id: ElementId,
    base: Div,
    label: SharedString,
    icon: &'static str,
    inert: bool,
    shrinks: bool,
    on_click: OnPress,
}

impl SmallButton {
    /// Where there's too little room the label ends in an ellipsis.
    pub fn shrinks(mut self) -> Self {
        self.shrinks = true;
        self.base = self.base.flex_initial().min_w_0();
        self
    }

    pub fn keyed(mut self, id: impl Into<ElementId>) -> Self {
        self.id = id.into();
        self
    }
}

impl Styled for SmallButton {
    fn style(&mut self) -> &mut StyleRefinement {
        self.base.style()
    }
}

impl InteractiveElement for SmallButton {
    fn interactivity(&mut self) -> &mut Interactivity {
        self.base.interactivity()
    }
}

impl RenderOnce for SmallButton {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let focus = control_focus(self.id.clone(), window, cx);
        let focused = focus.is_focused(window);
        let inert = self.inert;
        self.base
            .key_context(CONTROL_CONTEXT)
            .map(|d| {
                if inert {
                    d
                } else {
                    pressable(
                        d.track_focus(&focus.tab_index(0).tab_stop(true))
                            .hover(|d| d.bg(palette::bg_control_hover()))
                            .cursor_pointer(),
                        self.on_click,
                    )
                }
            })
            .child(
                svg()
                    .path(self.icon)
                    .size(px(12.))
                    .flex_none()
                    .text_color(palette::text()),
            )
            .map(|d| match self.shrinks {
                true => d.child(div().min_w_0().truncate().child(self.label)),
                false => d.child(self.label),
            })
            .children(control_edge(tokens::RADIUS))
            .children(focus_ring(focused, tokens::RADIUS, cx))
    }
}

pub fn dialog_button(
    label: impl Into<SharedString>,
    primary: bool,
    on_click: impl Fn(&Press, &mut Window, &mut App) + 'static,
) -> DialogButton {
    let label = label.into();
    DialogButton {
        id: ElementId::Name(label.clone()),
        base: div()
            .flex_none()
            .px(tokens::SPACE_MD)
            .py(tokens::SPACE_XS)
            .rounded(tokens::RADIUS)
            .cursor_pointer()
            .map(|d| {
                if primary {
                    d.bg(palette::accent())
                        .text_color(palette::text_on_accent())
                } else {
                    d.bg(palette::bg_control())
                }
            }),
        label,
        primary,
        click_only: false,
        on_click: Rc::new(on_click),
    }
}

#[derive(IntoElement)]
pub struct DialogButton {
    id: ElementId,
    base: Div,
    label: SharedString,
    primary: bool,
    click_only: bool,
    on_click: OnPress,
}

impl DialogButton {
    pub fn keyed(mut self, id: impl Into<ElementId>) -> Self {
        self.id = id.into();
        self
    }

    /// Tab still reaches it, but Enter and Space on it do nothing: only a pointer press fires it.
    pub fn click_only(mut self) -> Self {
        self.click_only = true;
        self
    }
}

impl Styled for DialogButton {
    fn style(&mut self) -> &mut StyleRefinement {
        self.base.style()
    }
}

impl InteractiveElement for DialogButton {
    fn interactivity(&mut self) -> &mut Interactivity {
        self.base.interactivity()
    }
}

impl RenderOnce for DialogButton {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let focus = control_focus(self.id.clone(), window, cx);
        let focused = focus.is_focused(window);
        let primary = self.primary;
        let base = self
            .base
            .key_context(CONTROL_CONTEXT)
            .track_focus(&focus.tab_index(0).tab_stop(true))
            .map(|d| {
                if primary {
                    d.hover(|d| d.opacity(0.9))
                } else {
                    d.hover(|d| d.bg(palette::bg_control_hover()))
                }
            });
        let base = match self.click_only {
            true => pointer_only(base, self.on_click),
            false => pressable(base, self.on_click),
        };

        base.child(self.label)
            .children(control_edge(tokens::RADIUS).filter(|_| !primary))
            .children(focus_ring(focused, tokens::RADIUS, cx))
    }
}

/// The bar along a tool window's bottom edge: a hint or status on the left, the buttons on the
/// right.
pub fn window_footer() -> Div {
    div()
        .flex()
        .flex_row()
        .items_center()
        .justify_between()
        .gap(tokens::SPACE_SM)
        .px(tokens::SPACE_MD)
        .py(tokens::SPACE_SM)
        .border_t_1()
        .border_color(palette::border())
        .bg(palette::bg_panel())
}

/// The button group at the right of `window_footer`.
pub fn footer_buttons() -> Div {
    div().flex().flex_row().items_center().gap(tokens::SPACE_SM)
}

pub fn dialog_card(
    id: impl Into<ElementId>,
    body: impl IntoElement,
    footer: impl IntoElement,
) -> Div {
    div()
        .flex()
        .flex_col()
        .max_w_full()
        .max_h_full()
        .rounded(tokens::RADIUS)
        .bg(palette::bg_menu_opaque())
        .border_1()
        .border_color(palette::border_light())
        .shadow_md()
        // Confirms and consents draw here, so a workspace can't redraw their icons.
        .child(builtin_icons(DialogBody {
            id: id.into(),
            body: body.into_any_element(),
        }))
        .child(
            div()
                .flex_none()
                .px(tokens::SPACE_MD)
                .py(tokens::SPACE_SM)
                .border_t_1()
                .border_color(palette::border())
                .child(builtin_icons(footer)),
        )
}

const DIALOG_SCROLL_LANE: Pixels = px(16.);

#[derive(IntoElement)]
struct DialogBody {
    id: ElementId,
    body: AnyElement,
}

impl RenderOnce for DialogBody {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let scroll = window
            .with_id(self.id.clone(), |window| {
                window.use_keyed_state("dialog-body-scroll", cx, |_, _| ScrollHandle::new())
            })
            .read(cx)
            .clone();
        let cut_off = scroll.max_offset().height > px(0.);

        // A body allowed to shrink squeezes its own min_h_0 parts to nothing and never overflows.
        let column = div()
            .id(self.id)
            .flex()
            .flex_col()
            .min_h_0()
            .overflow_y_scroll()
            .track_scroll(&scroll)
            .p(tokens::SPACE_MD)
            .when(cut_off, |d| d.pr(DIALOG_SCROLL_LANE))
            .child(div().flex_none().flex().flex_col().child(self.body));

        div()
            .relative()
            .flex()
            .flex_col()
            .min_h_0()
            .child(column)
            .child(
                div()
                    .absolute()
                    .inset_0()
                    .child(Scrollbar::vertical(&scroll).scrollbar_show(ScrollbarShow::Always)),
            )
    }
}

pub struct ConfirmText {
    pub title: SharedString,
    pub body: SharedString,
    pub yes: SharedString,
}

pub fn destructive_confirm(
    focus: &FocusHandle,
    text: ConfirmText,
    on_cancel: impl Fn(&mut Window, &mut App) + 'static,
    on_yes: impl Fn(&Press, &mut Window, &mut App) + 'static,
    window: &mut Window,
    cx: &mut App,
) -> Div {
    if !focus.contains_focused(window, cx) {
        window.focus(focus);
    }

    let cancel = Rc::new(on_cancel);
    let on_key = {
        let cancel = cancel.clone();
        let focus = focus.clone();
        move |event: &KeyDownEvent, window: &mut Window, cx: &mut App| {
            if event.keystroke.modifiers.modified() {
                return;
            }

            let enter = event.keystroke.key == "enter" && focus.is_focused(window);
            if event.keystroke.key == "escape" || enter {
                cancel(window, cx);
                cx.stop_propagation();
            }
        }
    };

    let footer = div()
        .flex()
        .flex_row()
        .flex_wrap()
        .justify_end()
        .gap(tokens::SPACE_SM)
        .child(dialog_button(
            rox_i18n::t!("workspace-dialog-cancel"),
            true,
            move |_, window, cx| cancel(window, cx),
        ))
        .child(dialog_button(text.yes, false, on_yes));

    confirm_overlay(focus, text.title, text.body, footer).on_key_down(on_key)
}

/// Asks before something that can be undone. Enter says yes and Escape goes back, unless one of the
/// buttons has the focus.
pub fn ask_confirm(
    focus: &FocusHandle,
    text: ConfirmText,
    on_cancel: impl Fn(&mut Window, &mut App) + 'static,
    on_yes: impl Fn(&mut Window, &mut App) + 'static,
    window: &mut Window,
    cx: &mut App,
) -> Div {
    if !focus.contains_focused(window, cx) {
        window.focus(focus);
    }

    let cancel = Rc::new(on_cancel);
    let yes = Rc::new(on_yes);
    let on_key = {
        let (cancel, yes) = (cancel.clone(), yes.clone());
        let focus = focus.clone();
        move |event: &KeyDownEvent, window: &mut Window, cx: &mut App| {
            if event.keystroke.modifiers.modified() {
                return;
            }

            match event.keystroke.key.as_str() {
                "escape" => cancel(window, cx),
                // An Enter still held from the field that asked isn't an answer.
                "enter" if focus.is_focused(window) && !event.is_held => yes(window, cx),
                _ => return,
            }
            cx.stop_propagation();
        }
    };

    let footer = div()
        .flex()
        .flex_row()
        .flex_wrap()
        .justify_end()
        .gap(tokens::SPACE_SM)
        .child(dialog_button(
            rox_i18n::t!("workspace-dialog-cancel"),
            false,
            move |_, window, cx| cancel(window, cx),
        ))
        .child(dialog_button(text.yes, true, move |_, window, cx| {
            yes(window, cx)
        }));

    confirm_overlay(focus, text.title, text.body, footer).on_key_down(on_key)
}

pub struct UnsavedText {
    pub title: SharedString,
    pub body: SharedString,
    pub save: SharedString,
    pub discard: SharedString,
}

/// Enter saves and Escape goes back, unless one of the buttons has the focus.
pub fn unsaved_confirm(
    focus: &FocusHandle,
    text: UnsavedText,
    on_stay: impl Fn(&mut Window, &mut App) + 'static,
    on_save: impl Fn(&mut Window, &mut App) + 'static,
    on_discard: impl Fn(&mut Window, &mut App) + 'static,
    window: &mut Window,
    cx: &mut App,
) -> Div {
    if !focus.contains_focused(window, cx) {
        window.focus(focus);
    }

    let stay = Rc::new(on_stay);
    let save = Rc::new(on_save);
    let on_key = {
        let (stay, save) = (stay.clone(), save.clone());
        let focus = focus.clone();
        move |event: &KeyDownEvent, window: &mut Window, cx: &mut App| {
            if event.keystroke.modifiers.modified() {
                return;
            }

            match event.keystroke.key.as_str() {
                "escape" => stay(window, cx),
                "enter" if focus.is_focused(window) => save(window, cx),
                _ => return,
            }
            cx.stop_propagation();
        }
    };

    let footer = div()
        .flex()
        .flex_row()
        .flex_wrap()
        .justify_end()
        .gap(tokens::SPACE_SM)
        .child(dialog_button(
            rox_i18n::t!("workspace-dialog-cancel"),
            false,
            move |_, window, cx| stay(window, cx),
        ))
        .child(dialog_button(text.discard, false, move |_, window, cx| {
            on_discard(window, cx)
        }))
        .child(dialog_button(text.save, true, move |_, window, cx| {
            save(window, cx)
        }));

    confirm_overlay(focus, text.title, text.body, footer).on_key_down(on_key)
}

fn confirm_overlay(
    focus: &FocusHandle,
    title: SharedString,
    body: SharedString,
    footer: Div,
) -> Div {
    let body = div()
        .flex()
        .flex_col()
        .gap(tokens::SPACE_MD)
        .child(div().child(title))
        .child(
            div()
                .text_xs()
                .text_color(palette::text_muted())
                .child(body),
        );

    div()
        .absolute()
        .inset_0()
        .occlude()
        .flex()
        .items_center()
        .justify_center()
        .track_focus(focus)
        .p(tokens::SPACE_MD)
        .bg(gpui::rgba(0x00000066))
        .text_sm()
        .text_color(palette::text())
        .child(dialog_card("destructive-confirm-body", body, footer).w(px(320.)))
}

pub fn dialog_icon_button(
    label: impl Into<SharedString>,
    icon: &'static str,
    inert: bool,
    on_click: impl Fn(&Press, &mut Window, &mut App) + 'static,
) -> DialogIconButton {
    let label = label.into();
    DialogIconButton {
        id: ElementId::Name(format!("{label}:{icon}").into()),
        base: div()
            .flex()
            .flex_row()
            .flex_none()
            .items_center()
            .gap(tokens::SPACE_XS)
            .px(tokens::SPACE_MD)
            .py(tokens::SPACE_XS)
            .rounded(tokens::RADIUS)
            .bg(palette::bg_control())
            .when(inert, |d| d.opacity(0.5)),
        label,
        icon,
        inert,
        on_click: Rc::new(on_click),
    }
}

#[derive(IntoElement)]
pub struct DialogIconButton {
    id: ElementId,
    base: Div,
    label: SharedString,
    icon: &'static str,
    inert: bool,
    on_click: OnPress,
}

impl DialogIconButton {
    pub fn keyed(mut self, id: impl Into<ElementId>) -> Self {
        self.id = id.into();
        self
    }
}

impl Styled for DialogIconButton {
    fn style(&mut self) -> &mut StyleRefinement {
        self.base.style()
    }
}

impl InteractiveElement for DialogIconButton {
    fn interactivity(&mut self) -> &mut Interactivity {
        self.base.interactivity()
    }
}

impl RenderOnce for DialogIconButton {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let focus = control_focus(self.id.clone(), window, cx);
        let focused = focus.is_focused(window);
        let inert = self.inert;
        self.base
            .key_context(CONTROL_CONTEXT)
            .map(|d| {
                if inert {
                    d
                } else {
                    pressable(
                        d.track_focus(&focus.tab_index(0).tab_stop(true))
                            .hover(|d| d.bg(palette::bg_control_hover()))
                            .cursor_pointer(),
                        self.on_click,
                    )
                }
            })
            .child(
                svg()
                    .path(self.icon)
                    .size(px(14.))
                    .flex_none()
                    .text_color(palette::text()),
            )
            .child(self.label)
            .children(control_edge(tokens::RADIUS))
            .children(focus_ring(focused, tokens::RADIUS, cx))
    }
}

pub const SELECT_W: Pixels = px(190.);

/// The popup defers, so never host one inside another deferred overlay: gpui 0.2.2 panics.
pub fn select_field(
    id: impl Into<ElementId>,
    label: impl Into<SharedString>,
    placeholder: bool,
) -> SelectField {
    SelectField {
        base: div()
            .id(id)
            .flex()
            .flex_row()
            .items_center()
            .justify_between()
            .gap(tokens::SPACE_XS)
            .w(SELECT_W)
            .h(tokens::CONTROL_H)
            .px(tokens::SPACE_SM)
            .text_xs()
            .overflow_hidden()
            .rounded(tokens::RADIUS)
            .bg(palette::bg_control())
            .border_1()
            .cursor_pointer(),
        label: label.into(),
        placeholder,
        glyph: None,
        open: false,
    }
}

#[derive(IntoElement)]
pub struct SelectField {
    base: Stateful<Div>,
    label: SharedString,
    placeholder: bool,
    glyph: Option<SharedString>,
    open: bool,
}

impl SelectField {
    /// An icon drawn before the label.
    pub fn glyph(mut self, path: Option<SharedString>) -> Self {
        self.glyph = path;
        self
    }
}

impl Styled for SelectField {
    fn style(&mut self) -> &mut StyleRefinement {
        self.base.style()
    }
}

impl InteractiveElement for SelectField {
    fn interactivity(&mut self) -> &mut Interactivity {
        self.base.interactivity()
    }
}

impl Selectable for SelectField {
    fn selected(mut self, selected: bool) -> Self {
        self.open = selected;
        self
    }

    fn is_selected(&self) -> bool {
        self.open
    }
}

impl gpui_component::menu::DropdownMenu for SelectField {}

impl RenderOnce for SelectField {
    fn render(self, _: &mut Window, _: &mut App) -> impl IntoElement {
        let SelectField {
            base,
            label,
            placeholder,
            glyph,
            open,
        } = self;
        base.border_color(if open {
            palette::accent()
        } else {
            palette::control_edge().unwrap_or_else(palette::border)
        })
        .hover(|d| d.bg(palette::bg_control_hover()))
        .when_some(glyph, |d, path| {
            d.child(
                svg()
                    .path(path)
                    .size(px(14.))
                    .flex_none()
                    .text_color(palette::text()),
            )
        })
        .child(
            div()
                .flex_1()
                .min_w_0()
                .truncate()
                .when(placeholder, |d| d.text_color(palette::text_muted()))
                .child(label),
        )
        .child(
            svg()
                .path(icons::CHEVRON_DOWN)
                .size(px(12.))
                .flex_none()
                .text_color(if open {
                    palette::accent()
                } else {
                    palette::text_muted()
                }),
        )
    }
}

pub fn menu_button(
    id: impl Into<ElementId>,
    label: impl Into<SharedString>,
    icon: &'static str,
) -> MenuButton {
    MenuButton {
        base: div()
            .id(id)
            .flex()
            .flex_row()
            .flex_none()
            .items_center()
            .gap(tokens::SPACE_XS)
            .px(tokens::SPACE_SM)
            .py(px(2.))
            .text_xs()
            .rounded(tokens::RADIUS)
            .bg(palette::bg_control())
            .cursor_pointer(),
        label: label.into(),
        icon: Some(icon),
        open: false,
    }
}

#[derive(IntoElement)]
pub struct MenuButton {
    base: Stateful<Div>,
    label: SharedString,
    icon: Option<&'static str>,
    open: bool,
}

impl MenuButton {
    /// Drops the leading icon, for a button whose icon stands beside it as a target of its own.
    pub fn without_icon(mut self) -> Self {
        self.icon = None;
        self
    }
}

impl Styled for MenuButton {
    fn style(&mut self) -> &mut StyleRefinement {
        self.base.style()
    }
}

impl InteractiveElement for MenuButton {
    fn interactivity(&mut self) -> &mut Interactivity {
        self.base.interactivity()
    }
}

impl Selectable for MenuButton {
    fn selected(mut self, selected: bool) -> Self {
        self.open = selected;
        self
    }

    fn is_selected(&self) -> bool {
        self.open
    }
}

impl gpui::StatefulInteractiveElement for MenuButton {}

impl gpui_component::menu::DropdownMenu for MenuButton {}

impl RenderOnce for MenuButton {
    fn render(self, _: &mut Window, _: &mut App) -> impl IntoElement {
        let MenuButton {
            base,
            label,
            icon,
            open,
        } = self;

        base.hover(|d| d.bg(palette::bg_control_hover()))
            .when(open, |d| d.bg(palette::bg_control_active()))
            .children(control_edge(tokens::RADIUS))
            .when_some(icon, |d, icon| {
                d.child(
                    svg()
                        .path(icon)
                        .size(px(14.))
                        .flex_none()
                        .text_color(palette::text()),
                )
            })
            .when(!label.is_empty(), |d| {
                d.child(
                    div()
                        .flex_1()
                        .min_w_0()
                        .overflow_hidden()
                        .truncate()
                        .child(label),
                )
            })
            .child(
                svg()
                    .path(icons::CHEVRON_DOWN)
                    .size(px(10.))
                    .flex_none()
                    .text_color(if open {
                        palette::accent()
                    } else {
                        palette::text_muted()
                    }),
            )
    }
}

pub fn icon_button(
    icon: &'static str,
    inert: bool,
    on_click: impl Fn(&Press, &mut Window, &mut App) + 'static,
) -> IconButton {
    IconButton {
        id: ElementId::Name(icon.into()),
        base: div()
            .flex_none()
            .p(tokens::SPACE_XS)
            .rounded(tokens::RADIUS)
            .when(inert, |d| d.opacity(0.5)),
        icon,
        size: px(14.),
        inert,
        filled: false,
        on_click: Rc::new(on_click),
    }
}

#[derive(IntoElement)]
pub struct IconButton {
    id: ElementId,
    base: Div,
    icon: &'static str,
    size: Pixels,
    inert: bool,
    filled: bool,
    on_click: OnPress,
}

impl IconButton {
    pub fn icon_size(mut self, size: Pixels) -> Self {
        self.size = size;
        self
    }

    pub fn keyed(mut self, id: impl Into<ElementId>) -> Self {
        self.id = id.into();
        self
    }

    pub fn filled(mut self) -> Self {
        self.filled = true;
        self.base = self.base.bg(palette::bg_control());
        self
    }
}

impl Styled for IconButton {
    fn style(&mut self) -> &mut StyleRefinement {
        self.base.style()
    }
}

impl InteractiveElement for IconButton {
    fn interactivity(&mut self) -> &mut Interactivity {
        self.base.interactivity()
    }
}

impl RenderOnce for IconButton {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let focus = control_focus(self.id.clone(), window, cx);
        let focused = focus.is_focused(window);
        let inert = self.inert;
        let hover = if self.filled {
            palette::bg_control_hover()
        } else {
            palette::bg_control()
        };
        self.base
            .key_context(CONTROL_CONTEXT)
            .map(|d| {
                if inert {
                    d
                } else {
                    pressable(
                        d.track_focus(&focus.tab_index(0).tab_stop(true))
                            .hover(move |d| d.bg(hover))
                            .cursor_pointer(),
                        self.on_click,
                    )
                }
            })
            .child(
                svg()
                    .path(self.icon)
                    .size(self.size)
                    .flex_none()
                    .text_color(palette::text()),
            )
            .children(control_edge(tokens::RADIUS))
            .children(focus_ring(focused, tokens::RADIUS, cx))
    }
}

/// A row's name that opens the row's card. The info glyph beside it shows while the row's
/// `group` is hovered or the name holds focus.
pub fn card_name(
    id: impl Into<ElementId>,
    group: impl Into<SharedString>,
    name: impl Into<SharedString>,
    tip: impl Into<SharedString>,
    on_click: impl Fn(&Press, &mut Window, &mut App) + 'static,
) -> CardName {
    CardName {
        id: id.into(),
        group: group.into(),
        name: name.into(),
        tip: tip.into(),
        on_click: Rc::new(on_click),
    }
}

#[derive(IntoElement)]
pub struct CardName {
    id: ElementId,
    group: SharedString,
    name: SharedString,
    tip: SharedString,
    on_click: OnPress,
}

impl RenderOnce for CardName {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let focus = control_focus(self.id.clone(), window, cx);
        let focused = focus.is_focused(window);
        let tip = self.tip;

        // Text takes its colour when it's laid out, before gpui knows what's hovered, so the
        // hover is kept as state and drawn on the next frame.
        let hover = window.use_keyed_state(
            ElementId::NamedChild(Box::new(self.id.clone()), "hover".into()),
            cx,
            |_, _| false,
        );
        let hovered = *hover.read(cx);

        let glyph = svg()
            .path(icons::INFO)
            .size(px(12.))
            .flex_none()
            .text_color(match hovered {
                true => palette::accent(),
                false => palette::text_muted(),
            });

        let name = pressable(
            div()
                .id(self.id)
                .relative()
                .min_w_0()
                .flex()
                .flex_row()
                .items_center()
                .gap(tokens::SPACE_XS)
                .rounded(tokens::RADIUS)
                .key_context(CONTROL_CONTEXT)
                .track_focus(&focus.tab_index(0).tab_stop(true))
                .cursor_pointer()
                .when(hovered, |d| d.text_color(palette::accent()))
                .on_hover(move |now, _, cx| {
                    hover.update(cx, |hovered, cx| {
                        if *hovered != *now {
                            *hovered = *now;
                            cx.notify();
                        }
                    });
                })
                .tooltip(move |window, cx| {
                    gpui_component::tooltip::Tooltip::new(tip.clone()).build(window, cx)
                }),
            self.on_click,
        )
        .child(div().min_w_0().truncate().child(self.name))
        .child(
            div()
                .flex_none()
                .flex()
                .opacity(if focused { 1. } else { 0. })
                .group_hover(self.group, |s| s.opacity(1.))
                .child(glyph),
        )
        .children(focus_ring(focused, tokens::RADIUS, cx));

        // The row keeps its full width, and the name takes only what its text needs.
        div().min_w_0().flex().flex_row().child(name)
    }
}

pub const OVER: f32 = 4.0;

/// The tightest case, 30 s on the 30 s to 12 h buffer, needs a ratio of 7 to 6: a fortieth.
const LOG_STEP: f32 = 0.025;

#[derive(Clone, Copy)]
pub struct Span {
    min: f32,
    max: f32,
    unit: &'static str,
    decimals: usize,
    over: f32,
    duration: bool,
    log: bool,
}

pub fn ceiling(min: f32, max: f32) -> f32 {
    min + (max - min) * OVER
}

pub fn span(min: f32, max: f32, unit: &'static str) -> Span {
    Span {
        min,
        max,
        unit,
        decimals: 0,
        over: OVER,
        duration: false,
        log: false,
    }
}

pub fn span_secs(min: f32, max: f32) -> Span {
    Span {
        min,
        max,
        unit: " s",
        decimals: 0,
        over: OVER,
        duration: true,
        log: false,
    }
}

pub fn fmt_duration_secs(secs: f32) -> String {
    let total = secs.max(0.0).round() as u64;
    let (hours, minutes, seconds) = (total / 3600, total / 60 % 60, total % 60);

    if hours > 0 {
        return match minutes {
            0 => format!("{hours} h"),
            _ => format!("{hours} h {minutes} min"),
        };
    }

    if minutes > 0 {
        return match seconds {
            0 => format!("{minutes} min"),
            _ => format!("{minutes} min {seconds} s"),
        };
    }

    format!("{seconds} s")
}

pub fn parse_duration_secs(text: &str) -> Option<f32> {
    let text = text.trim().replace(',', ".").to_ascii_lowercase();
    let mut rest = text.as_str();
    let mut total = 0.0;
    let mut read = false;

    while !rest.trim_start().is_empty() {
        rest = rest.trim_start();

        let digits = rest
            .find(|c: char| !c.is_ascii_digit() && c != '.')
            .unwrap_or(rest.len());
        let value = rest[..digits].parse::<f32>().ok()?;
        rest = rest[digits..].trim_start();
        let letters = rest
            .find(|c: char| !c.is_ascii_alphabetic())
            .unwrap_or(rest.len());
        let scale = match &rest[..letters] {
            "" | "s" | "sec" | "secs" => 1.0,
            "m" | "min" | "mins" => 60.0,
            "h" | "hr" | "hrs" => 3600.0,
            _ => return None,
        };
        rest = &rest[letters..];

        total += value * scale;
        read = true;
    }

    read.then_some(total)
}

fn duration_step(secs: f32) -> f32 {
    match secs {
        s if s < 120.0 => 5.0,
        s if s < 900.0 => 15.0,
        s if s < 3600.0 => 60.0,
        s if s < 10800.0 => 300.0,
        _ => 900.0,
    }
}

impl Span {
    pub fn decimals(mut self, n: usize) -> Self {
        self.decimals = n;
        self
    }

    pub fn hard(mut self) -> Self {
        self.over = 1.0;
        self
    }

    /// How high a typed value goes, where that isn't a few times the slider's own end.
    pub fn typed_to(mut self, most: f32) -> Self {
        self.over = (most - self.min) / (self.max - self.min);
        self
    }

    pub fn log(mut self) -> Self {
        self.log = true;
        self.over = 1.0;
        self
    }

    fn fraction(&self, value: f32) -> f32 {
        self.unclamped(value).clamp(0.0, 1.0)
    }

    fn unclamped(&self, value: f32) -> f32 {
        if self.log {
            let ratio = (value / self.min).max(f32::MIN_POSITIVE);

            return ratio.ln() / (self.max / self.min).ln();
        }

        (value - self.min) / (self.max - self.min)
    }

    fn step(&self) -> f32 {
        if self.log {
            return LOG_STEP;
        }

        let smallest = 10f32.powi(-(self.decimals as i32)) / (self.max - self.min);
        smallest.max(0.01)
    }

    fn value(&self, fraction: f32) -> f32 {
        let raw = match self.log {
            true => self.min * (self.max / self.min).powf(fraction),
            false => self.min + fraction * (self.max - self.min),
        };

        if self.duration {
            let step = duration_step(raw);

            return (raw / step).round() * step;
        }

        let step = 10f32.powi(self.decimals as i32);
        (raw * step).round() / step
    }

    fn readout(&self, value: f32) -> String {
        if self.duration {
            return fmt_duration_secs(value);
        }

        let number = rox_i18n::format::format_float(value as f64, self.decimals as u8);

        if self.unit == "%" {
            return rox_i18n::t!("unit-percent", value = number).to_string();
        }

        format!("{number}{}", self.unit)
    }

    fn edit_text(&self, value: f32) -> String {
        if self.duration {
            return fmt_duration_secs(value);
        }

        format!("{:.*}", self.decimals, value)
    }

    fn parse(&self) -> panel::ParseTyped {
        match self.duration {
            true => parse_duration_secs,
            false => panel::parse_number,
        }
    }
}

pub fn scalar<P: 'static>(
    scrub: &ScrubState,
    edit: &panel::ValueEdit,
    value: f32,
    span: Span,
    apply: impl Fn(&mut P, f32, &mut Context<P>) + Clone + 'static,
    cx: &mut Context<P>,
) -> Div {
    scalar_sized(
        scrub,
        edit,
        value,
        span,
        panel::SliderWidth::Fixed,
        apply,
        cx,
    )
}

#[allow(clippy::too_many_arguments)]
pub fn scalar_sized<P: 'static>(
    scrub: &ScrubState,
    edit: &panel::ValueEdit,
    value: f32,
    span: Span,
    width: panel::SliderWidth,
    apply: impl Fn(&mut P, f32, &mut Context<P>) + Clone + 'static,
    cx: &mut Context<P>,
) -> Div {
    panel::value_slider_edit_typed(
        scrub,
        edit,
        span.fraction(value),
        span.readout(value),
        span.edit_text(value),
        span.over,
        width,
        span.step(),
        span.parse(),
        move |typed| span.unclamped(typed),
        move |this, fraction, cx| apply(this, span.value(fraction), cx),
        cx,
    )
}

#[derive(Default)]
pub struct SidesScrub {
    linked: ScrubState,
    sides: [ScrubState; 4],
}

const SIDE_ICONS: [&str; 4] = [
    icons::PANEL_TOP,
    icons::PANEL_RIGHT,
    icons::PANEL_BOTTOM,
    icons::PANEL_LEFT,
];

#[allow(clippy::too_many_arguments)]
pub fn sides_control<P: 'static>(
    scrub: &SidesScrub,
    edit: &panel::ValueEdit,
    value: Sides,
    split: bool,
    span: Span,
    on_split: impl Fn(&mut P, bool, &mut Context<P>) + Clone + 'static,
    apply: impl Fn(&mut P, Option<Side>, f32, &mut Context<P>) + Clone + 'static,
    cx: &mut Context<P>,
) -> Div {
    const LINK: &[(&str, ())] = &[(icons::LINK, ())];
    let link = panel::icon_toggles(
        LINK,
        move |_| !split,
        move |this: &mut P, _, cx| on_split(this, !split, cx),
        cx,
    );
    let control = if split {
        let mut column = div().flex().flex_col().gap(tokens::SPACE_XS);
        for (i, side) in Side::ALL.into_iter().enumerate() {
            let apply = apply.clone();
            column = column.child(
                div()
                    .flex()
                    .flex_row()
                    .items_center()
                    .gap(tokens::SPACE_XS)
                    .child(
                        svg()
                            .path(SIDE_ICONS[i])
                            .size(px(14.))
                            .flex_none()
                            .text_color(palette::text_muted()),
                    )
                    .child(scalar(
                        &scrub.sides[i],
                        edit,
                        value.get(side),
                        span,
                        move |this: &mut P, v, cx| apply(this, Some(side), v, cx),
                        cx,
                    )),
            );
        }
        column
    } else {
        scalar(
            &scrub.linked,
            edit,
            value.top,
            span,
            move |this: &mut P, v, cx| apply(this, None, v, cx),
            cx,
        )
    };
    div()
        .flex()
        .flex_row()
        .items_center()
        .gap(tokens::SPACE_XS)
        .child(link)
        .child(control)
}

pub fn slider_edit<P: 'static>(
    scrub: &ScrubState,
    edit: &panel::ValueEdit,
    value: f32,
    apply: impl Fn(&mut P, f32, &mut Context<P>) + Clone + 'static,
    cx: &mut Context<P>,
) -> Div {
    panel::value_slider_edit(
        scrub,
        edit,
        value,
        rox_i18n::format::format_percent((value * 100.0).round() as f64),
        format!("{}", (value * 100.0).round() as u32),
        |v| v / 100.0,
        apply,
        cx,
    )
}

pub fn color_cell(
    control: AnyElement,
    label: impl Into<SharedString>,
    marked: bool,
    trailing: Option<AnyElement>,
) -> Div {
    div()
        .flex_1()
        .min_w_0()
        .flex()
        .flex_row()
        .items_center()
        .gap(tokens::SPACE_XS)
        .child(control)
        .child(
            div()
                .flex_1()
                .min_w_0()
                .truncate()
                .text_xs()
                .text_color(if marked {
                    palette::text()
                } else {
                    palette::text_muted()
                })
                .child(label.into()),
        )
        .when_some(trailing, |d, trailing| d.child(trailing))
}

/// A color cell made to stand out, for a window opened to show that one color.
pub fn marked_cell(
    cell: Div,
    id: impl Into<ElementId>,
    anchor: Option<ScrollAnchor>,
) -> AnyElement {
    // Around the cell and off its layout, so the marked color sits where it always does.
    let ring = div()
        .absolute()
        .inset(px(-3.))
        .rounded(tokens::RADIUS)
        .border_2()
        .border_color(palette::accent());

    cell.id(id)
        .relative()
        .rounded(tokens::RADIUS)
        .bg(palette::alpha(palette::accent(), 0x26))
        .child(ring)
        .anchor_scroll(anchor)
        .into_any_element()
}

pub fn role_label(name: &str) -> SharedString {
    rox_i18n::try_translate(&palette::role_key(name))
        .unwrap_or_else(|| SharedString::from(name.replace('_', " ")))
}

pub fn role_group_label(group: &str) -> SharedString {
    rox_i18n::try_translate(&palette::group_key(group))
        .unwrap_or_else(|| SharedString::from(group.to_owned()))
}

pub fn role_link<P: 'static>(
    id: impl Into<ElementId>,
    linked: Option<&'static str>,
    skip: Option<&'static str>,
    pick: impl Fn(&mut P, &'static str, &mut Window, &mut Context<P>) + Clone + 'static,
    cx: &mut Context<P>,
) -> AnyElement {
    let weak = cx.entity().downgrade();
    Button::new(id)
        .icon(Icon::default().path(icons::LINK))
        .xsmall()
        .map(|b| {
            if linked.is_some() {
                b.primary()
            } else {
                b.ghost()
            }
        })
        .dropdown_menu(move |mut menu, _, _| {
            menu = menu.scrollable(true).max_h(px(320.));
            let mut group = "";
            for target in ROLES {
                if skip == Some(target.name) {
                    continue;
                }
                if target.group != group {
                    group = target.group;
                    menu = menu.item(PopupMenuItem::label(role_group_label(group)));
                }

                let weak = weak.clone();
                let pick = pick.clone();
                menu = menu.item(
                    PopupMenuItem::new(role_label(target.name))
                        .checked(linked == Some(target.name))
                        .on_click(move |_, window, cx| {
                            if let Some(this) = weak.upgrade() {
                                this.update(cx, |this, cx| pick(this, target.name, window, cx));
                            }
                        }),
                );
            }
            menu
        })
        .into_any_element()
}

pub fn role_grid(columns: usize, mut cell: impl FnMut(usize) -> AnyElement) -> Div {
    let mut body = div().flex().flex_col().gap(tokens::SPACE_XS);
    let mut i = 0;
    while i < ROLES.len() {
        let group = ROLES[i].group;
        let end = ROLES[i..]
            .iter()
            .position(|role| role.group != group)
            .map(|n| i + n)
            .unwrap_or(ROLES.len());
        body = body.child(header(role_group_label(group)));
        for row_start in (i..end).step_by(columns) {
            let mut row = div().flex().flex_row().gap(tokens::SPACE_SM);
            for j in row_start..row_start + columns {
                row = row.child(if j < end {
                    cell(j)
                } else {
                    div().flex_1().into_any_element()
                });
            }
            body = body.child(row);
        }
        i = end;
    }
    body
}

/// A count on the top right corner of the 16 px icon centred in a panel. It covers the panel, so
/// it goes in a `relative` box of the panel's own size. With too little room beside the icon the
/// count moves left, as far as the panel's centre.
pub fn icon_badge(text: SharedString, bg: Rgba, color: Rgba) -> Div {
    div()
        .absolute()
        .inset_0()
        .flex()
        .flex_row()
        .items_center()
        .child(div().flex_basis(relative(0.5)).flex_shrink().min_w_0())
        .child(
            div()
                .flex_none()
                .relative()
                .top(px(-8.))
                .ml(px(2.))
                .mr(px(1.))
                .px(px(4.))
                .whitespace_nowrap()
                .rounded_full()
                .bg(bg)
                .text_color(color)
                .text_size(px(9.))
                .line_height(px(12.))
                .child(text),
        )
}

#[cfg(test)]
mod tests {
    use super::{
        COLOR_CELL_MIN_W, OVER, Query, ceiling, fmt_duration_secs, grid_columns,
        parse_duration_secs, role_label, span, span_secs,
    };

    #[test]
    fn a_color_grid_adds_a_column_only_when_the_page_has_room_for_it() {
        assert_eq!(grid_columns(COLOR_CELL_MIN_W * 2.9), 2);
        assert_eq!(grid_columns(COLOR_CELL_MIN_W * 3.), 3);
        assert_eq!(grid_columns(COLOR_CELL_MIN_W * 3.9), 3);
        assert_eq!(grid_columns(COLOR_CELL_MIN_W * 1.), 2);
        assert_eq!(grid_columns(COLOR_CELL_MIN_W * 9.), 4);
    }

    #[test]
    fn a_role_label_comes_from_the_locale() {
        rox_i18n::pin_thread_locale("de");
        assert_eq!(role_label("accent"), "Akzent");
        assert_eq!(role_label("bg_menu_hover"), "Menü (Hover)");
    }

    #[test]
    fn a_role_with_no_message_reads_as_its_name() {
        rox_i18n::pin_thread_locale("de");
        assert_eq!(role_label("bg_mystery_fill"), "bg mystery fill");
    }

    #[test]
    fn every_palette_role_and_group_has_a_message() {
        rox_i18n::pin_thread_locale("en-CA");
        for role in rox_design::palette::ROLES {
            let key = rox_design::palette::role_key(role.name);
            assert!(rox_i18n::try_translate(&key).is_some(), "{key}");
            let key = rox_design::palette::group_key(role.group);
            assert!(rox_i18n::try_translate(&key).is_some(), "{key}");
        }
    }

    #[test]
    fn a_duration_reads_back_as_the_seconds_it_was_written_from() {
        for secs in [30.0, 45.0, 120.0, 600.0, 3600.0, 5400.0, 10800.0, 43200.0] {
            let written = fmt_duration_secs(secs);
            assert_eq!(parse_duration_secs(&written), Some(secs), "{written}");
        }
        assert_eq!(fmt_duration_secs(30.0), "30 s");
        assert_eq!(fmt_duration_secs(120.0), "2 min");
        assert_eq!(fmt_duration_secs(600.0), "10 min");
        assert_eq!(fmt_duration_secs(3600.0), "1 h");
        assert_eq!(fmt_duration_secs(5400.0), "1 h 30 min");
        assert_eq!(fmt_duration_secs(43200.0), "12 h");
        assert_eq!(fmt_duration_secs(95.0), "1 min 35 s");
    }

    #[test]
    fn the_duration_input_takes_what_a_person_would_type() {
        assert_eq!(parse_duration_secs("600"), Some(600.0));
        assert_eq!(parse_duration_secs("600s"), Some(600.0));
        assert_eq!(parse_duration_secs(" 10min "), Some(600.0));
        assert_eq!(parse_duration_secs("1,5 min"), Some(90.0));
        assert_eq!(parse_duration_secs("1h30min"), Some(5400.0));
        assert_eq!(parse_duration_secs("2 HRS"), Some(7200.0));
        assert_eq!(parse_duration_secs(""), None);
        assert_eq!(parse_duration_secs("later"), None);
        assert_eq!(parse_duration_secs("10 fortnights"), None);
    }

    #[test]
    fn a_log_strip_puts_the_middle_at_the_geometric_mean() {
        let span = span_secs(30.0, 43200.0).log();
        assert_eq!(span.value(0.0), 30.0);
        assert_eq!(span.value(1.0), 43200.0);

        assert_eq!(span.value(0.5), 1140.0);
        assert!((span.fraction(1140.0) - 0.5).abs() < 0.01);

        for secs in [30.0, 300.0, 1800.0, 7200.0, 43200.0] {
            assert_eq!(span.value(span.fraction(secs)), secs);
        }
    }

    #[test]
    fn an_arrow_press_moves_a_log_strip_everywhere_on_it() {
        let span = span_secs(30.0, 43200.0).log();
        let presses = (1.0 / span.step()).round() as u32;
        for press in 0..presses {
            let here = span.value(press as f32 * span.step());
            let next = span.value(((press + 1) as f32 * span.step()).min(1.0));
            assert!(next > here, "stuck at {here} s");
        }
    }

    #[test]
    fn a_query_needs_every_term_in_some_text() {
        let q = Query::parse("  Cross Fade ");
        assert!(q.active());
        assert!(q.hits(&["Crossfade", "fade between tracks"]));
        assert!(q.hits(&["fade", "cross"]));
        assert!(!q.hits(&["Cross only"]));
        assert!(!q.hits(&[]));
    }

    #[test]
    fn the_empty_query_matches_everything() {
        let q = Query::parse("   ");
        assert!(!q.active());
        assert!(q.hits(&["whatever"]));
        assert!(q.hits(&[]));
    }

    #[test]
    fn typed_values_round_trip_through_the_strip() {
        let px = span(0., 24., " px");
        for typed in [0., 1., 12., 24., 60., 96.] {
            assert_eq!(px.value(px.unclamped(typed)), typed);
        }

        let offset = span(18., 72., " px");
        for typed in [18., 30., 72., 200.] {
            assert_eq!(offset.value(offset.unclamped(typed)), typed);
        }

        let tenths = span(0.5, 4., " s").decimals(1);
        for typed in [0.5, 1.4, 4.0, 9.3] {
            assert_eq!(tenths.value(tenths.unclamped(typed)), typed);
        }
    }

    #[test]
    fn the_strip_pins_at_its_ends() {
        let px = span(0., 24., " px");
        assert_eq!(px.fraction(96.), 1.0);
        assert_eq!(px.fraction(24.), 1.0);
        assert_eq!(px.fraction(-8.), 0.0);
    }

    #[test]
    fn the_ceiling_is_the_input_headroom() {
        let px = span(18., 72., " px");
        assert_eq!(ceiling(18., 72.), px.value(OVER));
        assert_eq!(ceiling(0., 24.), 96.);
    }

    #[test]
    fn hard_spans_stop_at_the_top() {
        let percent = span(0., 100., "%").hard();
        assert_eq!(percent.over, 1.0);
        assert_eq!(percent.value(percent.over), 100.);
    }
}

#[cfg(test)]
mod search_tests {
    use gpui::{IntoElement as _, div};

    use super::{Query, Section};

    #[test]
    fn accents_do_not_have_to_be_typed() {
        assert!(Query::parse("prereglages").hits(&["Préréglages"]));
        assert!(Query::parse("uberblenden").hits(&["Überblenden"]));
        assert!(Query::parse("GROSSE").hits(&["Größe"]));
    }

    #[test]
    fn every_term_has_to_land_somewhere() {
        assert!(Query::parse("row height").hits(&["Row Height"]));
        assert!(Query::parse("row gap").hits(&["Row Height", "gap spacing"]));
        assert!(!Query::parse("row missing").hits(&["Row Height", "gap spacing"]));
    }

    #[test]
    fn an_empty_query_is_not_a_filter() {
        assert!(!Query::parse("   ").active());
    }

    #[test]
    fn a_row_with_no_terms_only_shows_without_a_search() {
        let idle = Section::bare(&Query::parse(""), |rows| {
            rows.custom(&[], || div().into_any_element())
        });
        assert_eq!(idle.hits, 1);

        let searching = Section::bare(&Query::parse("gapless"), |rows| {
            rows.custom(&[], || unreachable!("a dropped row never builds"))
        });
        assert_eq!(searching.hits, 0);
        assert!(searching.body.is_none());
    }

    #[test]
    fn a_labelled_row_matches_its_label_and_keywords() {
        let count = |text: &str| {
            Section::bare(&Query::parse(text), |rows| {
                rows.labelled("Columns", &["fields"], || div().into_any_element())
            })
            .hits
        };
        assert_eq!(count("colu"), 1);
        assert_eq!(count("field"), 1);
        assert_eq!(count("stripes"), 0);
    }

    #[test]
    fn a_described_row_matches_its_description_too() {
        let count = |text: &str| {
            Section::bare(&Query::parse(text), |rows| {
                rows.described("Columns", "Which fields to show", &["table"], || {
                    div().into_any_element()
                })
            })
            .hits
        };
        assert_eq!(count("colu"), 1);
        assert_eq!(count("which fields"), 1);
        assert_eq!(count("table show"), 1);
        assert_eq!(count("stripes"), 0);
    }

    #[test]
    fn a_dynamic_row_matches_its_description() {
        let count = |text: &str| {
            Section::bare(&Query::parse(text), |rows| {
                rows.row_dyn(
                    &["table"],
                    "Columns",
                    Some("Which fields to show".into()),
                    div(),
                )
            })
            .hits
        };
        assert_eq!(count("colu"), 1);
        assert_eq!(count("which fields"), 1);
        assert_eq!(count("table show"), 1);
        assert_eq!(count("stripes"), 0);
    }

    #[test]
    fn a_noted_row_matches_its_title_and_its_note() {
        let drawn = |text: &str| {
            let mut drawn = false;
            let section = Section::bare(&Query::parse(text), |rows| {
                rows.keyed_noted(
                    "panel-max-fps",
                    &["fps"],
                    div(),
                    vec!["Held by the application".into()],
                    |_| {
                        drawn = true;
                        div().into_any_element()
                    },
                )
            });
            (section.hits, drawn)
        };
        assert_eq!(drawn("maximum"), (1, true));
        assert_eq!(drawn("held by"), (1, true));
        assert_eq!(drawn("stripes"), (0, false));
    }
}

#[cfg(test)]
mod page_body_tests {
    use super::*;

    fn page() -> PageBody {
        let q = Query::parse("");
        let section = |title: &'static str| {
            Section::new(&q, "", title, None, |rows| {
                rows.custom(&[], || div().into_any_element())
            })
        };
        PageBody::new()
            .section(section("Interface"))
            .section(section("Window"))
    }

    #[test]
    fn a_named_section_gives_its_title() {
        let q = Query::parse("");
        let named = Section::new(&q, "", "Saved", None, |rows| {
            rows.custom(&[], || div().into_any_element())
        })
        .named("saved");
        let page = page().section(named);
        assert_eq!(page.title_of("saved"), Some("Saved".into()));
        assert_eq!(page.title_of("gone"), None);
    }

    #[test]
    fn a_section_is_found_where_it_draws() {
        assert_eq!(page().index_of(&"Window".into()), Some(1));
        assert_eq!(page().index_of(&"Gone".into()), None);
        assert_eq!(page().into_sections(None).len(), 2);
    }
}
