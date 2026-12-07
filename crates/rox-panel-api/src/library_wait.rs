use std::time::{Duration, Instant};

use gpui::{
    Context, Div, Entity, InteractiveElement, IntoElement, ParentElement, Render, SharedString,
    StatefulInteractiveElement, Styled, Task, Window, div,
};
use gpui_component::Sizable;
use rox_design::{palette, tokens};
use rox_services::catalog::{self, Library, Phase};

use crate::spin::Spinner;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Face {
    Rows,
    Wait,
    /// Idle and empty: open a first folder, or another when the set ones held nothing.
    Prompt {
        folders: bool,
    },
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

        Phase::Empty { .. } | Phase::Filled => None,
    }
}

/// A load shorter than this never shows its spinner. A warm launch loads in about three frames,
/// and a spinner that long reads as a flicker.
const HOLD_BACK: Duration = Duration::from_millis(150);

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

fn wait_face(line: SharedString) -> Div {
    div()
        .size_full()
        .flex()
        .flex_col()
        .items_center()
        .justify_center()
        .gap(tokens::SPACE_SM)
        .p(tokens::SPACE_MD)
        .text_center()
        .text_color(palette::text_muted())
        .child(Spinner::new().with_size(gpui_component::Size::Small))
        .child(div().child(line))
}

pub fn wait(view: &Entity<LibraryWait>) -> Div {
    div().flex_1().size_full().child(view.clone())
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

pub fn prompt(folders: bool, library: &Entity<Library>) -> impl IntoElement + use<> {
    let library = library.clone();
    let (title, note) = prompt_text(folders);
    div()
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
}
