//! Plays an album's moving cover in a view. A reel holds one clip and the frame on show, and takes
//! its next frame only once the view has drawn the last one and wants another, so a hidden or held
//! cover does no work at all.

use std::cell::{Cell, RefCell};
use std::path::Path;
use std::rc::Rc;
use std::sync::Arc;
use std::time::{Duration, Instant};

use async_channel::{Receiver, Sender};
use gpui::{
    App, AsyncApp, Context, Div, EntityId, FutureExt as _, RenderImage, SharedString, Task,
    WeakEntity, div, prelude::*,
};
use image::RgbaImage;
use rox_core::settings::visuals;
use rox_library::art::{AnimatedCover, animated_cover};
use rox_panel_api::pace;
use rox_panel_kit::ui::Rows;
use rox_services::clip::{self, Clip, Frame, Want};
use rox_services::ffmpeg;

use crate::assets::icons;
use crate::design::{palette, tokens};
use crate::panel;

/// How long a held cover keeps its decoder, so a short pause picks up at once.
const PARK_AFTER: Duration = Duration::from_secs(10);

/// A decoder that gives nothing for this long is taken to be stuck.
const STUCK_AFTER: Duration = Duration::from_secs(10);

/// Behind by more than this, the clip carries on from here instead of racing to catch up.
const LAG: Duration = Duration::from_millis(250);

/// How long the panel's size has to stand before the clip is decoded again to fit it.
const RESIZE_AFTER: Duration = Duration::from_millis(500);

/// The sides a cover is decoded at. Steps, so dragging a divider doesn't ask for a new size with
/// every pixel. The last is the most a frame costs: 4.5 MB for a square.
const SIDES: [u32; 7] = [256, 384, 512, 640, 768, 900, 1080];

/// For a cover with no still to have been laid out before it.
pub(crate) const SIDE_UNKNOWN: u32 = 640;

/// The step that shows a cover this many pixels long without stretching it.
pub(crate) fn side_for(pixels: f32) -> u32 {
    let last = SIDES[SIDES.len() - 1];
    SIDES
        .into_iter()
        .find(|side| *side as f32 >= pixels)
        .unwrap_or(last)
}

/// What a track's folder has to play.
#[derive(Clone, Debug, Default, PartialEq)]
pub(crate) enum Found {
    #[default]
    Nothing,
    Plays(AnimatedCover),
    /// A video, with no working ffmpeg to play it.
    NeedsFfmpeg(AnimatedCover),
}

impl Found {
    /// Reads the folder, and may run ffmpeg to see that it works.
    pub(crate) fn beside(track: &Path) -> Found {
        match animated_cover(track) {
            None => Found::Nothing,
            Some(cover) if cover.kind.is_video() && !ffmpeg::available() => {
                Found::NeedsFfmpeg(cover)
            }
            Some(cover) if clip::failed(&cover) => Found::Nothing,
            Some(cover) => Found::Plays(cover),
        }
    }

    pub(crate) fn plays(&self) -> Option<&AnimatedCover> {
        match self {
            Found::Plays(cover) => Some(cover),
            _ => None,
        }
    }
}

/// The frame on show. Its slide outlives the reel while it fades out.
#[derive(Default)]
pub(crate) struct Face {
    shown: RefCell<Option<Arc<RenderImage>>>,
    /// The frame before. The GPU can still be drawing it when the next one arrives, and a window
    /// frees a dropped image's texture at once.
    last: RefCell<Option<Arc<RenderImage>>>,
    ratio: Cell<f32>,
}

impl Face {
    pub(crate) fn shown(&self) -> Option<Arc<RenderImage>> {
        self.shown.borrow().clone()
    }

    pub(crate) fn ratio(&self) -> f32 {
        self.ratio.get()
    }

    /// Hands back the image nothing draws any more, for the caller to drop.
    fn show(&self, frame: Frame) -> Option<Arc<RenderImage>> {
        let pixels = RgbaImage::from_raw(frame.width, frame.height, frame.bgra)?;
        let image = Arc::new(RenderImage::new(vec![image::Frame::new(pixels)]));

        self.ratio
            .set(frame.width as f32 / frame.height.max(1) as f32);
        let before = self.shown.replace(Some(image));
        self.last.replace(before)
    }

    /// Every image minted for a frame stays in the atlas until it's dropped.
    pub(crate) fn clear(&self, cx: &mut App) {
        for image in [self.last.take(), self.shown.take()].into_iter().flatten() {
            drop_after_draw(image, cx);
        }
    }
}

/// During a render the app can't reach the window being drawn, and the GPU can still be on the
/// frame before. Both are over once the draw is.
pub(crate) fn drop_after_draw(image: Arc<RenderImage>, cx: &mut App) {
    cx.defer(move |cx| cx.drop_image(image, None));
}

/// Lets the clip on by one frame at a time.
struct Gate {
    playing: Cell<bool>,
    drawn: Cell<bool>,
    side: Cell<(u32, Instant)>,
    opened: Sender<()>,
}

impl Gate {
    fn new(side: u32) -> (Gate, Receiver<()>) {
        let (opened, open) = async_channel::bounded(1);
        let gate = Gate {
            playing: Cell::new(true),
            drawn: Cell::new(true),
            side: Cell::new((side, Instant::now())),
            opened,
        };
        (gate, open)
    }

    fn is_open(&self) -> bool {
        self.playing.get() && self.drawn.get()
    }

    fn drew(&self, playing: bool, side: u32) {
        self.playing.set(playing);
        self.drawn.set(true);
        if self.side.get().0 != side {
            self.side.set((side, Instant::now()));
        }

        if self.is_open() {
            let _ = self.opened.try_send(());
        }
    }
}

/// A view that shows a reel.
pub(crate) trait Screen: Sized + 'static {
    /// The clip can't go on, and [`Found::beside`] won't offer it again.
    fn reel_failed(&mut self, cover: &AnimatedCover, cx: &mut Context<Self>);
}

pub(crate) struct Reel {
    cover: AnimatedCover,
    face: Rc<Face>,
    gate: Rc<Gate>,
    _play: Task<()>,
}

impl Reel {
    /// `panel` is the panel whose frame rate limit holds the clip.
    pub(crate) fn new<S: Screen>(
        cover: AnimatedCover,
        side: u32,
        panel: EntityId,
        cx: &mut Context<S>,
    ) -> Reel {
        let face = Rc::new(Face::default());
        let (gate, open) = Gate::new(side);
        let gate = Rc::new(gate);

        let play = Play {
            cover: cover.clone(),
            face: face.clone(),
            gate: gate.clone(),
            open,
            panel,
        };
        let _play = cx.spawn(async move |screen, cx| {
            let Err(reason) = play.run(&screen, cx).await else {
                return;
            };

            clip::note_failure(&play.cover, &reason);
            screen
                .update(cx, |screen: &mut S, cx| screen.reel_failed(&play.cover, cx))
                .ok();
        });

        Reel {
            cover,
            face,
            gate,
            _play,
        }
    }

    pub(crate) fn cover(&self) -> &AnimatedCover {
        &self.cover
    }

    pub(crate) fn face(&self) -> &Rc<Face> {
        &self.face
    }

    /// Call it from the view's render. It's what lets the next frame come.
    pub(crate) fn drew(&self, playing: bool, side: u32) {
        self.gate.drew(playing, side);
    }
}

/// When the next frame goes up, by the clip's own clock.
#[derive(Default)]
struct Timeline {
    next: Option<Instant>,
}

impl Timeline {
    /// The moment for a frame that lasts this long, or None when its time is already over and
    /// `more` say there's another to show instead. `held` is the earliest a frame rate limit
    /// allows.
    fn place(
        &mut self,
        lasts: Duration,
        now: Instant,
        held: Option<Instant>,
        more: bool,
    ) -> Option<Instant> {
        let start = match self.next {
            Some(next) if now.saturating_duration_since(next) <= LAG => next,
            _ => now,
        };
        self.next = Some(start + lasts);

        let at = held.map_or(start, |held| held.max(start));
        if more && at.max(now) >= start + lasts {
            return None;
        }
        Some(at)
    }

    fn rest(&mut self) {
        self.next = None;
    }
}

struct Play {
    cover: AnimatedCover,
    face: Rc<Face>,
    gate: Rc<Gate>,
    open: Receiver<()>,
    panel: EntityId,
}

impl Play {
    /// Ends only with a reason the clip can't go on, or with the view.
    async fn run<S: 'static>(
        &self,
        screen: &WeakEntity<S>,
        cx: &mut AsyncApp,
    ) -> Result<(), String> {
        let timers = cx.background_executor().clone();
        let mut clip: Option<(u32, Clip)> = None;
        let mut from = Duration::ZERO;
        let mut line = Timeline::default();
        let mut clock = pace::Clock::default();

        loop {
            if !self.gate.is_open() {
                let soon = self.opened().with_timeout(PARK_AFTER, &timers).await;
                if soon.is_err() {
                    clip = None;
                    self.opened().await;
                }
            }

            let (side, since) = self.gate.side.get();
            if clip.as_ref().is_some_and(|(had, _)| *had != side) && since.elapsed() >= RESIZE_AFTER
            {
                clip = None;
            }

            let (_, frames) = clip.get_or_insert_with(|| {
                line.rest();
                let want = Want {
                    side,
                    fps: visuals::app_limit(),
                    from,
                };
                (side, Clip::open(&self.cover, want))
            });
            let frame = frames
                .next()
                .with_timeout(STUCK_AFTER, &timers)
                .await
                .map_err(|_| "it gave no frame in time".to_string())??;

            let fps = rox_panel_api::share::fps(self.panel, None);
            let now = Instant::now();
            from = frame.at + frame.lasts;
            let held = clock.due(fps, now);
            let Some(at) = line.place(frame.lasts, now, held, frames.ready()) else {
                continue;
            };

            let wait = at.saturating_duration_since(now);
            if !wait.is_zero() {
                timers.timer(wait).await;
            }
            clock.went(fps, Instant::now());
            visuals::note_drawn();

            self.gate.drawn.set(false);
            let shown = screen.update(cx, |_, cx| {
                if let Some(old) = self.face.show(frame) {
                    cx.drop_image(old, None);
                }
                cx.notify();
            });
            if shown.is_err() {
                return Ok(());
            }
        }
    }

    async fn opened(&self) {
        while !self.gate.is_open() {
            // The reel holds the other end for as long as this runs.
            if self.open.recv().await.is_err() {
                return;
            }
        }
    }
}

/// What a view says in place of a video cover it has no working ffmpeg for.
pub(crate) fn ffmpeg_note() -> SharedString {
    rox_i18n::t!("cover-animated-needs-ffmpeg")
}

pub(crate) fn setup_button() -> impl IntoElement {
    rox_panel_kit::ui::small_button(
        rox_i18n::t!("ffmpeg-setup-open"),
        icons::DOWNLOAD,
        false,
        |_, _, cx| rox_panel_api::openers::ffmpeg_setup(cx),
    )
    .text_color(palette::text_bright())
}

pub(crate) fn setup_note(lines: Vec<SharedString>) -> Div {
    pace::note(lines).items_start().child(setup_button())
}

pub(crate) const SWITCH_KEYWORDS: &[&str] =
    &["animated", "animation", "gif", "video", "motion", "ffmpeg"];

/// The Animated Cover switch of a wall of albums, which says itself which album plays.
pub(crate) fn switch_row<'a, P: 'static>(
    rows: Rows<'a>,
    description: SharedString,
    on: bool,
    lacks_ffmpeg: bool,
    set: impl Fn(&mut P, bool, &mut Context<P>) + 'static,
    cx: &mut Context<P>,
) -> Rows<'a> {
    let label = rox_i18n::t!("cover-animated");
    let shown = description.clone();

    rows.described(&label.clone(), &description, SWITCH_KEYWORDS, || {
        div()
            .flex()
            .flex_col()
            .gap(tokens::SPACE_MD)
            .child(rox_panel_kit::setting_row_dyn(
                label,
                Some(shown),
                panel::toggle(on, set, cx),
            ))
            .when(on && lacks_ffmpeg, |d| {
                d.child(setup_note(vec![ffmpeg_note()]))
            })
            .into_any_element()
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ms(n: u64) -> Duration {
        Duration::from_millis(n)
    }

    fn frame(shade: u8) -> Frame {
        Frame {
            width: 2,
            height: 1,
            bgra: vec![shade; 8],
            at: Duration::ZERO,
            lasts: ms(40),
        }
    }

    #[test]
    fn a_cover_is_decoded_at_the_step_that_covers_it() {
        assert_eq!(side_for(0.), 256);
        assert_eq!(side_for(256.), 256);
        assert_eq!(side_for(257.), 384);
        assert_eq!(side_for(5000.), 1080);
    }

    #[test]
    fn a_frame_leaves_the_atlas_one_frame_after_it_leaves_the_screen() {
        let face = Face::default();
        assert!(face.show(frame(1)).is_none());
        let first = face.shown().unwrap();
        assert_eq!(face.ratio(), 2.0);

        assert!(face.show(frame(2)).is_none(), "it may still be drawn");
        let dropped = face.show(frame(3)).unwrap();
        assert!(Arc::ptr_eq(&dropped, &first));
    }

    #[test]
    fn a_frame_waits_for_a_draw_and_for_the_music() {
        let (gate, open) = Gate::new(256);
        assert!(gate.is_open(), "the first frame waits for nothing");

        gate.drawn.set(false);
        assert!(!gate.is_open());
        gate.drew(true, 256);
        assert!(gate.is_open());
        assert!(open.try_recv().is_ok());

        gate.drew(false, 256);
        assert!(!gate.is_open(), "drawn while paused");
        assert!(open.try_recv().is_err());
    }

    #[test]
    fn frames_follow_the_clips_own_clock() {
        let start = Instant::now();
        let mut line = Timeline::default();

        assert_eq!(line.place(ms(40), start, None, true), Some(start));
        let soon = start + ms(5);
        assert_eq!(line.place(ms(60), soon, None, true), Some(start + ms(40)));
        assert_eq!(line.place(ms(40), soon, None, true), Some(start + ms(100)));
    }

    #[test]
    fn a_frame_whose_time_is_over_is_passed_by_unless_its_the_only_one() {
        let start = Instant::now();
        let mut line = Timeline::default();
        line.place(ms(40), start, None, true);

        // Frame two ran from 40 to 80 ms, and it's 90.
        let late = start + ms(90);
        assert_eq!(line.place(ms(40), late, None, true), None);
        assert!(line.place(ms(40), late, None, true).is_some());

        let later = start + ms(300);
        assert!(line.place(ms(40), later, None, false).is_some());
    }

    #[test]
    fn a_limit_thins_the_frames_and_keeps_the_speed() {
        let start = Instant::now();
        let mut line = Timeline::default();
        let mut clock = pace::Clock::default();
        let mut now = start;
        let mut shown = Vec::new();

        // Ten seconds of 30 fps under a limit of 10.
        for index in 0..300u32 {
            let held = clock.due(Some(10), now);
            let lasts = Duration::from_secs(1) / 30;
            if let Some(at) = line.place(lasts, now, held, true) {
                now = at.max(now);
                clock.went(Some(10), now);
                shown.push((index, now));
            }
        }

        assert!((95..=101).contains(&shown.len()), "{}", shown.len());
        let (index, at) = *shown.last().unwrap();
        let due = start + Duration::from_secs(1) / 30 * index;
        assert!(at.saturating_duration_since(due) <= ms(101));
    }

    #[test]
    fn a_long_rest_carries_on_from_here() {
        let start = Instant::now();
        let mut line = Timeline::default();
        line.place(ms(40), start, None, true);

        let back = start + Duration::from_secs(60);
        assert_eq!(line.place(ms(40), back, None, true), Some(back));
        assert_eq!(line.place(ms(40), back, None, true), Some(back + ms(40)));
    }
}
