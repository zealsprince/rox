use std::collections::HashMap;
use std::time::{Duration, Instant};

use gpui::{
    AnyElement, App, Context, Div, Entity, Global, InteractiveElement, IntoElement, ParentElement,
    Render, RenderOnce, SharedString, StatefulInteractiveElement, Styled, Task, WeakEntity, Window,
    WindowId, canvas, div,
};
use rox_design::{palette, tokens};
use rox_services::catalog::{self, Library, Phase};

use crate::spin::{HOLD_BACK, wait_face};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Face {
    Rows,
    Wait,
    /// Idle and empty: open a first folder, or another when the set ones held nothing.
    Prompt {
        folders: bool,
    },
    /// The database couldn't be opened.
    Unopened,
    NoMatches,
    /// Tracks in the projection, none of them this panel's to show.
    Bare,
}

pub fn face(phase: Phase, rows: bool, searching: bool) -> Face {
    if rows {
        return Face::Rows;
    }

    match phase {
        Phase::Loading | Phase::Scanning { .. } => Face::Wait,
        Phase::Empty { folders } => Face::Prompt { folders },
        Phase::Unopened => Face::Unopened,
        Phase::Filled if searching => Face::NoMatches,
        Phase::Filled => Face::Bare,
    }
}

pub fn wait_line(phase: Phase) -> Option<SharedString> {
    match phase {
        Phase::Loading => Some(rox_i18n::t!("library-wait-loading")),

        Phase::Scanning { stopping: true, .. } => Some(rox_i18n::t!("library-wait-stopping")),

        Phase::Scanning { total: 0, .. } => Some(rox_i18n::t!("library-wait-listing")),

        Phase::Scanning { done, total, .. } => Some(rox_i18n::t!(
            "library-wait-reading",
            done = done as u64,
            total = total as u64
        )),

        Phase::Empty { .. } | Phase::Unopened | Phase::Filled => None,
    }
}

/// Whether the wait stays blank a little longer. Only a load holds back: a scan says how far it
/// has got from the start. The panel's face stays the wait, so nothing else shows in its place.
fn held_back(phase: Phase, waited: Duration) -> bool {
    matches!(phase, Phase::Loading) && waited < HOLD_BACK
}

pub struct LibraryWait {
    library: Entity<Library>,
    // When this load began, keyed by the library's revision, which moves on every landing.
    since: Option<(u64, Instant)>,
    reveal: Option<Task<()>>,
}

impl LibraryWait {
    pub fn new(library: Entity<Library>) -> Self {
        Self {
            library,
            since: None,
            reveal: None,
        }
    }

    fn waited(&mut self, revision: u64, cx: &mut Context<Self>) -> Duration {
        let since = match self.since {
            Some((seen, since)) if seen == revision => since,
            _ => {
                let now = Instant::now();
                self.since = Some((revision, now));
                self.reveal = Some(cx.spawn(async move |this, cx| {
                    cx.background_executor().timer(HOLD_BACK).await;
                    this.update(cx, |_, cx| cx.notify()).ok();
                }));
                now
            }
        };
        since.elapsed()
    }
}

impl Render for LibraryWait {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let (phase, revision) = {
            let library = self.library.read(cx);
            (library.phase(), library.revision())
        };
        let Some(line) = wait_line(phase) else {
            self.since = None;
            self.reveal = None;
            return div();
        };

        if held_back(phase, self.waited(revision, cx)) {
            return div();
        }

        // The mark's steps re-render this view, and that keeps the line current while a scan runs.
        wait_face(line)
    }
}

pub fn wait(view: &Entity<LibraryWait>) -> Div {
    div().flex_1().size_full().child(view.clone())
}

/// The wait for a panel that shows the library, where only the window's largest one draws it.
pub fn shared_wait(view: &Entity<LibraryWait>) -> impl IntoElement + use<> {
    Spoken {
        face: wait(view).into_any_element(),
    }
}

fn prompt_text(folders: bool) -> (SharedString, SharedString) {
    if folders {
        (
            rox_i18n::t!("grid-library-empty"),
            rox_i18n::t!("library-empty-found-nothing"),
        )
    } else {
        (
            rox_i18n::t!("library-empty-title"),
            rox_i18n::t!("library-empty-note"),
        )
    }
}

/// Only the window's largest library panel draws it. The rest stay blank, so one window asks once.
pub fn prompt(folders: bool, library: &Entity<Library>) -> impl IntoElement + use<> {
    let library = library.clone();
    let (title, note) = prompt_text(folders);

    let face = div()
        .id("library-prompt")
        .flex_1()
        .size_full()
        .flex()
        .flex_col()
        .items_center()
        .justify_center()
        .gap(tokens::SPACE_SM)
        .p(tokens::SPACE_MD)
        .text_center()
        .cursor_pointer()
        .on_click(move |_, _, cx| catalog::browse(&library, cx))
        .child(div().text_lg().child(title))
        .child(div().text_color(palette::text_muted()).child(note))
        .into_any_element();

    Spoken { face }
}

/// Says why there's no library to show, drawn like the prompt by the window's largest panel.
pub fn unopened(library: &Entity<Library>, cx: &App) -> impl IntoElement + use<> {
    let why = library.read(cx).unopened().unwrap_or_default();

    let face = div()
        .flex_1()
        .size_full()
        .flex()
        .flex_col()
        .items_center()
        .justify_center()
        .gap(tokens::SPACE_SM)
        .p(tokens::SPACE_MD)
        .text_center()
        .child(
            div()
                .text_lg()
                .child(rox_i18n::t!("library-unopened-title")),
        )
        .child(rox_i18n::t!(
            "library-unopened-reason",
            reason = why.to_string()
        ))
        .child(
            div()
                .text_color(palette::text_muted())
                .child(rox_i18n::t!("library-unopened-note")),
        )
        .into_any_element();

    Spoken { face }
}

// ── One panel speaks for the window ──

#[derive(Default)]
struct Floor(HashMap<WindowId, Vec<Seat>>);

impl Global for Floor {}

struct Seat {
    voice: WeakEntity<Voice>,
    area: f32,
}

/// Kept as element state, so it goes when its panel leaves the screen, behind a tab included.
struct Voice {
    window: WindowId,
    area: Option<f32>,
    speaks: bool,
}

impl Voice {
    fn new(window: &Window, cx: &mut Context<Self>) -> Self {
        let window = window.window_handle().window_id();
        cx.on_release(move |_, cx| settle_floor(window, cx))
            .detach();

        Voice {
            window,
            area: None,
            speaks: false,
        }
    }
}

/// The first on a tie, so two equal panels don't trade places.
fn largest(areas: impl IntoIterator<Item = f32>) -> Option<usize> {
    areas
        .into_iter()
        .enumerate()
        .reduce(|most, next| if next.1 > most.1 { next } else { most })
        .map(|(at, _)| at)
}

fn measured(voice: &Entity<Voice>, area: f32, cx: &mut App) {
    let window = voice.update(cx, |voice, _| {
        voice.area = Some(area);
        voice.window
    });

    let seats = cx.default_global::<Floor>().0.entry(window).or_default();
    match seats.iter_mut().find(|seat| seat.voice == *voice) {
        Some(seat) => seat.area = area,
        None => seats.push(Seat {
            voice: voice.downgrade(),
            area,
        }),
    }

    settle_floor(window, cx);
}

fn settle_floor(window: WindowId, cx: &mut App) {
    let floor = &mut cx.default_global::<Floor>().0;
    let Some(seats) = floor.get_mut(&window) else {
        return;
    };

    seats.retain(|seat| seat.voice.upgrade().is_some());
    if seats.is_empty() {
        floor.remove(&window);
        return;
    }

    let speaker = largest(seats.iter().map(|seat| seat.area));
    let voices: Vec<_> = seats.iter().map(|seat| seat.voice.clone()).collect();

    for (at, voice) in voices.into_iter().enumerate() {
        let speaks = speaker == Some(at);
        voice
            .update(cx, |voice, cx| {
                if voice.speaks != speaks {
                    voice.speaks = speaks;
                    cx.notify();
                }
            })
            .ok();
    }
}

#[derive(IntoElement)]
struct Spoken {
    face: AnyElement,
}

impl RenderOnce for Spoken {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let voice =
            window.use_keyed_state("library-voice", cx, |window, cx| Voice::new(window, cx));
        let speaks = voice.read(cx).speaks;

        let measure = canvas(
            move |bounds, _, cx| {
                let area = f32::from(bounds.size.width) * f32::from(bounds.size.height);

                // gpui drops a notify made while the window draws.
                if voice.read(cx).area != Some(area) {
                    cx.defer(move |cx| measured(&voice, area, cx));
                }
            },
            |_, _, _, _| {},
        )
        .absolute()
        .size_full();

        div()
            .relative()
            .flex_1()
            .size_full()
            .child(measure)
            .children(speaks.then_some(self.face))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const LOADING: Phase = Phase::Loading;
    const LISTING: Phase = Phase::Scanning {
        done: 0,
        total: 0,
        stopping: false,
    };
    const READING: Phase = Phase::Scanning {
        done: 300,
        total: 2_000,
        stopping: false,
    };
    const NO_FOLDER: Phase = Phase::Empty { folders: false };
    const FOUND_NOTHING: Phase = Phase::Empty { folders: true };

    #[test]
    fn each_library_phase_picks_its_face_when_a_panel_has_no_rows() {
        for searching in [false, true] {
            assert_eq!(face(LOADING, false, searching), Face::Wait);
            assert_eq!(face(LISTING, false, searching), Face::Wait);
            assert_eq!(face(READING, false, searching), Face::Wait);
            assert_eq!(
                face(NO_FOLDER, false, searching),
                Face::Prompt { folders: false }
            );
            assert_eq!(
                face(FOUND_NOTHING, false, searching),
                Face::Prompt { folders: true }
            );
        }
        assert_eq!(face(Phase::Unopened, false, true), Face::Unopened);
        assert_eq!(face(Phase::Filled, false, true), Face::NoMatches);
        assert_eq!(face(Phase::Filled, false, false), Face::Bare);
    }

    #[test]
    fn a_load_holds_its_spinner_back_and_a_scan_never_does() {
        let ms = Duration::from_millis;
        assert!(held_back(LOADING, ms(0)));
        assert!(held_back(LOADING, ms(149)));
        assert!(!held_back(LOADING, HOLD_BACK));
        assert!(!held_back(LOADING, ms(2_000)));
        for phase in [LISTING, READING] {
            assert!(!held_back(phase, ms(0)));
        }
    }

    #[test]
    fn rows_replace_the_wait_as_soon_as_a_panel_has_any() {
        for phase in [LOADING, LISTING, READING, Phase::Filled] {
            assert_eq!(face(phase, true, false), Face::Rows);
        }
    }

    #[test]
    fn the_wait_line_says_how_far_a_scan_has_got() {
        rox_i18n::pin_thread_locale("en-CA");
        let line = |phase| wait_line(phase).map(|text| text.to_string());
        assert_eq!(line(LOADING).as_deref(), Some("Loading the library"));
        assert_eq!(line(LISTING).as_deref(), Some("Looking for music files"));
        assert_eq!(line(READING).as_deref(), Some("Read 300 of 2,000 files"));
        let stopping = Phase::Scanning {
            done: 300,
            total: 2_000,
            stopping: true,
        };
        assert_eq!(line(stopping).as_deref(), Some("Stopping the scan"));
        assert_eq!(wait_line(NO_FOLDER), None);
        assert_eq!(wait_line(Phase::Filled), None);
    }

    #[test]
    fn the_prompt_offers_a_first_folder_or_says_the_set_ones_held_nothing() {
        rox_i18n::pin_thread_locale("en-CA");
        assert_eq!(prompt_text(false).0.as_ref(), "Open a music folder");
        assert_eq!(prompt_text(true).0.as_ref(), "The library is empty");
    }

    #[test]
    fn the_largest_panel_wins_and_the_first_wins_a_tie() {
        assert_eq!(largest([]), None);
        assert_eq!(largest([4.0]), Some(0));
        assert_eq!(largest([4.0, 9.0, 6.0]), Some(1));
        assert_eq!(largest([9.0, 9.0]), Some(0));
    }

    struct Panels {
        widths: Vec<f32>,
    }

    impl Render for Panels {
        fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
            div()
                .size_full()
                .flex()
                .children(self.widths.iter().enumerate().map(|(at, width)| {
                    div()
                        .id(("panel", at))
                        .w(gpui::px(*width))
                        .h(gpui::px(100.))
                        .child(Spoken {
                            face: div().into_any_element(),
                        })
                }))
        }
    }

    /// The area of each panel speaking, over every window.
    fn speaking(cx: &mut gpui::TestAppContext) -> Vec<f32> {
        // A test window draws at the end of a flush, so what a frame drops goes on the next one.
        cx.run_until_parked();
        cx.update(|_| {});
        cx.run_until_parked();

        cx.update(|cx| {
            let mut areas: Vec<f32> = cx
                .default_global::<Floor>()
                .0
                .values()
                .flatten()
                .filter_map(|seat| seat.voice.upgrade())
                .collect::<Vec<_>>()
                .into_iter()
                .filter(|voice| voice.read(cx).speaks)
                .filter_map(|voice| voice.read(cx).area)
                .collect();
            areas.sort_by(f32::total_cmp);
            areas
        })
    }

    #[gpui::test]
    fn one_panel_speaks_for_each_window(cx: &mut gpui::TestAppContext) {
        let window = cx.add_window(|_, _| Panels {
            widths: vec![50., 120., 80.],
        });
        assert_eq!(speaking(cx), [12_000.]);

        let set = |widths: Vec<f32>, cx: &mut gpui::TestAppContext| {
            window
                .update(cx, |panels, _, cx| {
                    panels.widths = widths;
                    cx.notify();
                })
                .unwrap();
        };

        set(vec![50., 120., 200.], cx);
        assert_eq!(speaking(cx), [20_000.], "a panel that grows takes over");

        set(vec![50., 120.], cx);
        assert_eq!(speaking(cx), [12_000.], "the next one speaks when it goes");

        cx.add_window(|_, _| Panels { widths: vec![30.] });
        assert_eq!(
            speaking(cx),
            [3_000., 12_000.],
            "a window answers for itself"
        );
    }
}
