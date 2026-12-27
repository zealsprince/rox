//! Asks what goes in when an add holds part of a grouping. The answer becomes the setting, so it
//! shows only until one is chosen. The Grouping tag means a medley to some people and a genre to
//! others, so the window shows how the library uses it.

use gpui::{
    App, Bounds, Context, Div, Entity, FocusHandle, KeyDownEvent, ScrollHandle, SharedString,
    Subscription, Window, div, prelude::*, px, size, svg,
};
use gpui_component::scroll::Scrollbar;

use rox_core::settings::GroupingAdd;
use rox_design::assets::icons;
use rox_design::{palette, tokens};
use rox_panel_api::grouping_adds::{Ask, Target};
use rox_panel_api::panel::{self, ModeSpec};
use rox_panel_kit::ui::{footer_buttons, small_button, window_footer};
use rox_services::backdrop::{NowPlayingArt, WindowBackdrop};
use rox_services::catalog::Library;
use rox_services::grouping_adds::{self, Part, TagUse};

/// More added tracks than this are counted instead of named.
const NAMED: usize = 4;

/// How many of a grouping's tracks, of the cut groupings and of the library's tags are listed.
const TRACKS: usize = 8;
const PARTS: usize = 3;
const TAGS: usize = 6;

const ANSWERS: [GroupingAdd; 3] = [GroupingAdd::Whole, GroupingAdd::Onward, GroupingAdd::Picked];

pub fn open(ask: Ask, cx: &mut App) {
    let bounds = Bounds::centered(None, size(px(640.), px(780.)), cx);
    panel::open_child_window(
        cx,
        || rox_i18n::t!("settings-playback-grouping-adds"),
        bounds,
        None,
        move |window, cx| cx.new(|cx| GroupingAsk::new(ask, window, cx)),
    );
}

pub(crate) fn label(answer: GroupingAdd) -> SharedString {
    match answer {
        GroupingAdd::Ask => rox_i18n::t!("grouping-add-ask"),
        GroupingAdd::Whole => rox_i18n::t!("grouping-add-whole"),
        GroupingAdd::Onward => rox_i18n::t!("grouping-add-onward"),
        GroupingAdd::Picked => rox_i18n::t!("grouping-add-picked"),
    }
}

/// A cut grouping as it's listed.
struct Shown {
    name: SharedString,
    album: SharedString,
    /// How far its tag reaches in the library.
    reach: Option<SharedString>,
    /// Each track's title, and whether it was picked.
    tracks: Vec<(SharedString, bool)>,
    /// The tracks past the listed ones.
    more: usize,
}

struct GroupingAsk {
    /// None once it's answered.
    ask: Option<Ask>,
    target: Target,
    parts: Vec<Shown>,
    more_parts: usize,
    /// Some of the library's other Grouping tags, and how many there are.
    tags: Vec<(SharedString, SharedString)>,
    tag_count: usize,
    options: Vec<ModeSpec<GroupingAdd>>,
    picked: GroupingAdd,
    focus: FocusHandle,
    scroll: ScrollHandle,
    backdrop: WindowBackdrop,
    now_art: Entity<NowPlayingArt>,
    _backdrop_changed: Subscription,
}

impl GroupingAsk {
    fn new(ask: Ask, window: &mut Window, cx: &mut Context<Self>) -> Self {
        let now_art = ask.state.now_art.clone();
        let _backdrop_changed = cx.observe(&now_art, |_, _, cx| cx.notify());
        let focus = cx.focus_handle();
        window.focus(&focus);

        let library = ask.state.library.read(cx);
        let uses = library
            .projection()
            .map(|projection| grouping_adds::tag_uses(projection))
            .unwrap_or_default();
        let (own, others): (Vec<TagUse>, Vec<TagUse>) = uses
            .into_iter()
            .partition(|tag| ask.cut.groupings.iter().any(|part| part.name == tag.name));

        let parts: Vec<Shown> = ask
            .cut
            .groupings
            .iter()
            .take(PARTS)
            .map(|part| shown(part, &own, library))
            .collect();
        let tags = grouping_adds::telling(&others, TAGS)
            .into_iter()
            .map(|tag| (tag.name.clone().into(), reach(tag)))
            .collect();
        let options = ANSWERS
            .iter()
            .map(|&answer| ModeSpec {
                label: label(answer),
                description: described(&ask, answer, library),
                value: answer,
            })
            .collect();

        GroupingAsk {
            target: ask.target,
            more_parts: ask.cut.groupings.len() - parts.len(),
            parts,
            tags,
            tag_count: others.len(),
            options,
            ask: Some(ask),
            picked: GroupingAdd::Picked,
            focus,
            scroll: ScrollHandle::new(),
            backdrop: WindowBackdrop::default(),
            now_art,
            _backdrop_changed,
        }
    }

    fn save(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let answer = self.picked;
        self.finish(answer, window, cx);
        self.target.setting().set(answer, cx);
    }

    fn finish(&mut self, answer: GroupingAdd, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(ask) = self.ask.take() {
            (ask.run)(answer, cx);
            window.remove_window();
        }
    }

    fn step(&mut self, by: usize, cx: &mut Context<Self>) {
        let at = ANSWERS.iter().position(|&answer| answer == self.picked);
        self.picked = ANSWERS[(at.unwrap_or(0) + by) % ANSWERS.len()];
        cx.notify();
    }

    fn on_key(&mut self, event: &KeyDownEvent, window: &mut Window, cx: &mut Context<Self>) {
        if event.keystroke.modifiers.modified() {
            return;
        }

        match event.keystroke.key.as_str() {
            "escape" => window.remove_window(),
            "enter" => self.save(window, cx),
            "down" => self.step(1, cx),
            "up" => self.step(ANSWERS.len() - 1, cx),
            _ => return,
        }
        cx.stop_propagation();
    }

    /// What was picked and how the library uses the tag.
    fn facts(&self) -> Div {
        let (count, tags) = (self.tag_count, &self.tags);

        div()
            .flex()
            .flex_col()
            .gap(tokens::SPACE_MD)
            .child(rox_i18n::t!("grouping-ask-intro"))
            .children(self.parts.iter().map(part_block))
            .when(self.more_parts > 0, |d| {
                d.child(note(rox_i18n::t!(
                    "grouping-ask-more-groupings",
                    count = self.more_parts as u64
                )))
            })
            .when(!tags.is_empty(), |d| {
                d.child(
                    div()
                        .flex()
                        .flex_col()
                        .gap(px(2.))
                        .child(rox_i18n::t!("grouping-ask-others", count = count as u64))
                        .children(
                            tags.iter()
                                .map(|(name, reach)| pair(name.clone(), Some(reach.clone()))),
                        )
                        .when(count > tags.len(), |d| {
                            d.child(note(rox_i18n::t!(
                                "grouping-ask-more",
                                count = (count - tags.len()) as u64
                            )))
                        }),
                )
            })
    }

    fn footer(&self, cx: &mut Context<Self>) -> Div {
        window_footer().justify_end().child(
            footer_buttons()
                .child(small_button(
                    rox_i18n::t!("grouping-ask-add"),
                    icons::CHECK,
                    false,
                    cx.listener(|this, _, window, cx| this.save(window, cx)),
                ))
                .child(small_button(
                    rox_i18n::t!("settings-common-cancel"),
                    icons::CLOSE,
                    false,
                    cx.listener(|_, _, window, _| window.remove_window()),
                )),
        )
    }
}

fn shown(part: &Part, uses: &[TagUse], library: &Library) -> Shown {
    let title = |id: i64| title(id, library).unwrap_or_default();

    // A long one is listed from a little before the first picked track.
    let first = part.tracks.iter().position(|&(_, picked)| picked);
    let from = match part.tracks.len() > TRACKS {
        true => first
            .unwrap_or(0)
            .saturating_sub(2)
            .min(part.tracks.len() - TRACKS),
        false => 0,
    };
    let tracks: Vec<(SharedString, bool)> = part
        .tracks
        .iter()
        .skip(from)
        .take(TRACKS)
        .map(|&(id, picked)| (title(id), picked))
        .collect();

    Shown {
        name: part.name.clone().into(),
        album: part.album.clone().into(),
        reach: uses.iter().find(|tag| tag.name == part.name).map(reach),
        more: part.tracks.len() - tracks.len(),
        tracks,
    }
}

fn title(id: i64, library: &Library) -> Option<SharedString> {
    let projection = library.projection()?;
    let title = projection.resolve(library.row_of(id)?).title;
    Some(SharedString::from(title.to_string()))
}

fn reach(tag: &TagUse) -> SharedString {
    let albums = rox_i18n::t!("status-count-albums", count = tag.albums as u64);
    let tracks = rox_i18n::t!("status-count-tracks", count = tag.tracks as u64);
    format!("{albums}, {tracks}").into()
}

/// What `answer` does, and which tracks it adds this time.
fn described(ask: &Ask, answer: GroupingAdd, library: &Library) -> SharedString {
    let does = match answer {
        GroupingAdd::Whole => rox_i18n::t!("grouping-ask-whole"),
        GroupingAdd::Onward => rox_i18n::t!("grouping-ask-onward"),
        GroupingAdd::Ask | GroupingAdd::Picked => return rox_i18n::t!("grouping-ask-picked"),
    };

    let others = ask.cut.others(answer);
    let titles: Vec<SharedString> = match others.len() <= NAMED {
        true => others
            .iter()
            .filter_map(|&id| title(id, library))
            .filter(|title| !title.is_empty())
            .collect(),
        false => Vec::new(),
    };
    let adds = if others.is_empty() {
        rox_i18n::t!("grouping-ask-adds-none")
    } else if titles.len() == others.len() {
        rox_i18n::t!("grouping-ask-adds", titles = titles.join(", "))
    } else {
        rox_i18n::t!("grouping-ask-adds-count", count = others.len() as u64)
    };

    format!("{does} {adds}").into()
}

fn part_block(part: &Shown) -> Div {
    let name = rox_i18n::t!(
        "grouping-ask-name",
        name = part.name.to_string(),
        album = part.album.to_string()
    );
    let tracks = part.tracks.iter().map(|(title, picked)| {
        div()
            .flex()
            .flex_row()
            .items_center()
            .gap(tokens::SPACE_SM)
            .text_xs()
            .text_color(match picked {
                true => palette::text_bright(),
                false => palette::text_muted(),
            })
            .child(div().flex_none().size(px(12.)).when(*picked, |d| {
                d.child(
                    svg()
                        .path(icons::CHECK)
                        .size(px(12.))
                        .text_color(palette::accent()),
                )
            }))
            .child(div().min_w_0().truncate().child(title.clone()))
    });

    div()
        .flex()
        .flex_col()
        .gap(px(2.))
        .child(name)
        .children(part.reach.clone().map(|reach| {
            note(rox_i18n::t!(
                "grouping-ask-reach",
                reach = reach.to_string()
            ))
        }))
        .children(tracks)
        .when(part.more > 0, |d| {
            d.child(note(rox_i18n::t!(
                "grouping-ask-more-tracks",
                count = part.more as u64
            )))
        })
}

fn pair(name: SharedString, value: Option<SharedString>) -> Div {
    div()
        .flex()
        .flex_row()
        .justify_between()
        .gap(tokens::SPACE_SM)
        .text_xs()
        .child(div().min_w_0().truncate().child(name))
        .children(value.map(|value| {
            div()
                .flex_none()
                .text_color(palette::text_muted())
                .child(value)
        }))
}

fn note(text: SharedString) -> Div {
    div()
        .text_xs()
        .text_color(palette::text_muted())
        .child(text)
}

impl Render for GroupingAsk {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        // Answered in another window or in the settings while this one was up.
        let chosen = self.target.setting().now();
        if chosen != GroupingAdd::Ask && self.ask.is_some() {
            cx.defer_in(window, move |this, window, cx| {
                this.finish(chosen, window, cx)
            });
        }

        let (what, later) = match self.target {
            Target::Queue => (
                rox_i18n::t!("grouping-ask-queue"),
                rox_i18n::t!("grouping-ask-queue-later"),
            ),
            Target::Playlist => (
                rox_i18n::t!("grouping-ask-playlist"),
                rox_i18n::t!("grouping-ask-playlist-later"),
            ),
        };
        let list = panel::mode_list(
            &self.options,
            self.picked,
            |_| true,
            |this: &mut Self, answer, cx| {
                this.picked = answer;
                cx.notify();
            },
            cx,
        );

        // The facts scroll in what's left, so the choices show in a short window too.
        let facts = div()
            .relative()
            .flex_1()
            .min_h_0()
            .child(
                div()
                    .id("grouping-ask-facts")
                    .size_full()
                    .overflow_y_scroll()
                    .track_scroll(&self.scroll)
                    .p(tokens::SPACE_MD)
                    .child(self.facts()),
            )
            .child(
                div()
                    .absolute()
                    .inset_0()
                    .child(Scrollbar::vertical(&self.scroll)),
            );
        let choices = div()
            .flex_none()
            .flex()
            .flex_col()
            .gap(tokens::SPACE_SM)
            .p(tokens::SPACE_MD)
            .border_t_1()
            .border_color(palette::border())
            .child(what)
            .child(list)
            .child(note(later));

        div()
            .size_full()
            .flex()
            .flex_col()
            .track_focus(&self.focus)
            .on_key_down(cx.listener(Self::on_key))
            .bg(palette::bg_elevated())
            .text_color(palette::text_bright())
            .text_sm()
            .children(self.backdrop.layer(&self.now_art, window, cx))
            .child(
                div()
                    .flex_1()
                    .min_h_0()
                    .flex()
                    .flex_col()
                    .bg(palette::bg_elevated())
                    .child(facts)
                    .child(choices),
            )
            .child(self.footer(cx))
    }
}
