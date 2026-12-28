//! Plays the moving cover of one album among many: the one under the pointer or the one picked,
//! as the wall it stands in says. A panel holds one of these, so it plays one clip at a time.

use std::rc::Rc;
use std::sync::Arc;
use std::time::Duration;

use gpui::{
    App, Context, DispatchPhase, Entity, EntityId, MouseExitEvent, MouseMoveEvent, Pixels,
    RenderImage, Subscription, Task, WeakEntity, Window,
};
use rox_library::art::AnimatedCover;

use crate::catalog::{Library, LibraryEvent};
use crate::reel::{self, Found, Reel, Screen};

/// How long an album has to stay the one meant before its folder is read, so a pointer on its way
/// across a wall starts nothing.
const DWELL: Duration = Duration::from_millis(150);

pub(crate) struct Preview {
    panel: EntityId,
    library: Entity<Library>,
    /// The album to play, by the id of the track its cover comes from.
    target: Option<i64>,
    found: Found,
    /// The last album met here with a video for a cover had no working ffmpeg to play it.
    lacks_ffmpeg: bool,
    reel: Option<Reel>,
    looking: bool,
    _look: Option<Task<()>>,
    _library_changed: Subscription,
    _drop_frames: Subscription,
}

impl Preview {
    pub(crate) fn new(panel: EntityId, library: Entity<Library>, cx: &mut Context<Self>) -> Self {
        let _library_changed =
            cx.subscribe(&library, |this: &mut Self, _, event: &LibraryEvent, cx| {
                if matches!(event, LibraryEvent::Updated) && this.target.is_some() && !this.looking
                {
                    this.look(Duration::ZERO, cx);
                }
            });
        let _drop_frames = cx.on_release(|this, cx| this.stop(cx));

        Preview {
            panel,
            library,
            target: None,
            found: Found::Nothing,
            lacks_ffmpeg: false,
            reel: None,
            looking: false,
            _look: None,
            _library_changed,
            _drop_frames,
        }
    }

    /// Says which album is meant. Call it from the panel's render, with None for no album.
    pub(crate) fn aim(&mut self, target: Option<i64>, cx: &mut Context<Self>) {
        let target = target.filter(|_| !rox_core::settings::reduce_motion());
        if self.target == target {
            return;
        }

        self.target = target;
        self.found = Found::Nothing;
        self.looking = false;
        self._look = None;
        self.stop(cx);
        if target.is_some() {
            self.look(DWELL, cx);
        }
    }

    /// Reads the album's folder, after `wait`. What plays carries on if it's still there.
    fn look(&mut self, wait: Duration, cx: &mut Context<Self>) {
        self.looking = true;
        self._look = Some(cx.spawn(async move |this, cx| {
            cx.background_executor().timer(wait).await;

            let track = this
                .update(cx, |this, cx| {
                    let library = this.library.read(cx);
                    let local = library.local_ids(&[this.target?]);
                    library.paths_for(&local).ok()?.pop()
                })
                .ok()
                .flatten();
            let found = match track {
                Some(track) => {
                    cx.background_executor()
                        .spawn(async move { Found::beside(&track) })
                        .await
                }
                None => Found::Nothing,
            };

            this.update(cx, |this, cx| this.land(found, cx)).ok();
        }));
    }

    fn land(&mut self, found: Found, cx: &mut Context<Self>) {
        self.looking = false;
        if self
            .reel
            .as_ref()
            .is_some_and(|reel| Some(reel.cover()) != found.plays())
        {
            self.stop(cx);
        }

        match &found {
            Found::NeedsFfmpeg(_) => self.lacks_ffmpeg = true,
            Found::Plays(cover) if cover.kind.is_video() => self.lacks_ffmpeg = false,
            _ => {}
        }
        if self.found != found {
            self.found = found;
            cx.notify();
        }
    }

    fn stop(&mut self, cx: &mut App) {
        if let Some(reel) = self.reel.take() {
            reel.face().clear(cx);
        }
    }

    /// The frame that stands in for the album's still cover, once there is one.
    pub(crate) fn frame(&self) -> Option<Arc<RenderImage>> {
        self.reel.as_ref()?.face().shown()
    }

    /// Call it from each draw that shows the album, whose cover fills a square `side` long. It
    /// starts the clip, and it's what lets the next frame come.
    pub(crate) fn drew(&mut self, side: Pixels, window: &Window, cx: &mut Context<Self>) {
        let ratio = self.reel.as_ref().map_or(0.0, |reel| reel.face().ratio());
        let density = rox_core::settings::visuals::density(window.scale_factor());
        let side = reel::side_for(cropped(f32::from(side), ratio) * density);

        match (&self.reel, self.found.plays()) {
            (Some(reel), _) => reel.drew(true, side),
            (None, Some(cover)) => {
                self.reel = Some(Reel::new(cover.clone(), side, self.panel, cx));
            }
            (None, None) => {}
        }
    }

    /// Whether the panel's settings have to say that a video here can't play.
    pub(crate) fn lacks_ffmpeg(&self) -> bool {
        self.lacks_ffmpeg
    }
}

/// Tells a panel when the pointer leaves the window and when it's back, which hover listeners
/// don't: they only hear moves. Call it from a paint pass.
pub(crate) fn watch_pointer<P: 'static>(
    panel: WeakEntity<P>,
    window: &mut Window,
    set: impl Fn(&mut P, bool, &mut Context<P>) + 'static,
) {
    let set = Rc::new(set);

    window.on_mouse_event({
        let (panel, set) = (panel.clone(), set.clone());
        move |_: &MouseExitEvent, phase, _, cx| {
            if phase == DispatchPhase::Capture {
                panel.update(cx, |panel, cx| set(panel, false, cx)).ok();
            }
        }
    });

    window.on_mouse_event(move |_: &MouseMoveEvent, phase, _, cx| {
        if phase == DispatchPhase::Capture {
            panel.update(cx, |panel, cx| set(panel, true, cx)).ok();
        }
    });
}

impl Screen for Preview {
    fn reel_failed(&mut self, cover: &AnimatedCover, cx: &mut Context<Self>) {
        if self.found.plays() == Some(cover) {
            self.found = Found::Nothing;
        }
        self.stop(cx);
        cx.notify();
    }
}

/// The longest side of a picture that covers a square, before it's cropped to it. `ratio` is zero
/// until the picture's shape is known.
fn cropped(side: f32, ratio: f32) -> f32 {
    match ratio > 0. {
        true => side * ratio.max(1. / ratio),
        false => side,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_wide_clip_is_decoded_to_cover_the_square() {
        assert_eq!(cropped(200., 0.), 200.);
        assert_eq!(cropped(200., 1.), 200.);
        assert_eq!(cropped(200., 2.), 400.);
        assert_eq!(cropped(200., 0.5), 400.);
    }
}
