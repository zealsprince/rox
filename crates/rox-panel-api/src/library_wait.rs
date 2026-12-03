use std::f32::consts::TAU;
use std::time::Duration;

use gpui::{
    Context, Div, Entity, InteractiveElement, IntoElement, ParentElement, Render, SharedString,
    StatefulInteractiveElement, Styled, Transformation, Window, div, radians,
};
use gpui_component::{Icon, IconName, Sizable};
use rox_design::{palette, tokens};
use rox_services::catalog::{self, Library, Phase};

const SPIN_STEPS: u8 = 16;

const SPIN_TICK: Duration = Duration::from_millis(60);

const STILL_TICK: Duration = Duration::from_millis(500);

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

#[derive(Default)]
struct Spin {
    step: u8,
}

impl Spin {
    fn advance(&mut self, still: bool) {
        if !still {
            self.step = (self.step + 1) % SPIN_STEPS;
        }
    }

    fn turn(&self, still: bool) -> f32 {
        if still {
            0.
        } else {
            self.step as f32 / SPIN_STEPS as f32
        }
    }
}

// Steps on a timer: an animation here would repaint the window every frame while it shows.
pub struct LibraryWait {
    library: Entity<Library>,
    spin: Spin,
    ticking: bool,
}

impl LibraryWait {
    pub fn new(library: Entity<Library>) -> Self {
        Self {
            library,
            spin: Spin::default(),
            ticking: false,
        }
    }

    fn tick(&mut self, still: bool, cx: &mut Context<Self>) {
        if self.ticking {
            return;
        }
        self.ticking = true;

        let every = if still { STILL_TICK } else { SPIN_TICK };
        cx.spawn(async move |this, cx| {
            cx.background_executor().timer(every).await;
            this.update(cx, |this, cx| {
                this.ticking = false;
                this.spin.advance(rox_core::settings::reduce_motion());
                cx.notify();
            })
            .ok();
        })
        .detach();
    }
}

impl Render for LibraryWait {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let Some(line) = wait_line(self.library.read(cx).phase()) else {
            return div();
        };
        let still = rox_core::settings::reduce_motion();

        // Only a drawn wait books its next tick, so a hidden or replaced one stops by itself.
        self.tick(still, cx);
        wait_face(line, self.spin.turn(still))
    }
}

fn wait_face(line: SharedString, turn: f32) -> Div {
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
        .child(
            Icon::new(IconName::LoaderCircle)
                .with_size(gpui_component::Size::Small)
                .transform(Transformation::rotate(radians(turn * TAU))),
        )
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
    fn reduce_motion_holds_the_spinner_still() {
        let mut spin = Spin::default();
        for _ in 0..5 {
            spin.advance(true);
        }
        assert_eq!(spin.turn(true), 0.);

        for _ in 0..4 {
            spin.advance(false);
        }
        assert_eq!(spin.turn(false), 0.25);
        assert_eq!(spin.turn(true), 0.);
    }
}
