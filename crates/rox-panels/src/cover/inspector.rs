//! The cover inspector: one window that shows a cover panel's art at full size, fitted on open,
//! with wheel zoom about the pointer and drag to pan. It holds the image it was opened on and
//! never follows the playing track. It shows the raw art, never the panel's disc rendering. An
//! album's moving cover is one more of its pictures, and plays for as long as it's the one shown.

use std::path::{Path, PathBuf};
use std::sync::Arc;

use gpui::{
    App, Bounds, ClipboardItem, ContentMask, Context, Corners, CursorStyle, Div, EntityId,
    FocusHandle, Global, HitboxBehavior, Image, ImageFormat, KeyBinding, MouseButton,
    MouseDownEvent, MouseMoveEvent, MouseUpEvent, RenderImage, ScrollDelta, ScrollWheelEvent,
    SharedString, Subscription, WeakEntity, Window, WindowHandle, actions, canvas, div, point,
    prelude::*, px, size,
};
use gpui_component::Root;
use image::Frame;
use rox_core::settings::{LayoutSize, Settings};
use rox_library::art::{AnimatedCover, Moving};
use rox_panel_kit::ui as settings_ui;
use rox_services::clip;

use super::ArtPick;
use crate::assets::icons;
use crate::design::{palette, tokens};
use crate::panel;
use crate::reel::{self, Found, Reel, Screen};

actions!(
    cover_inspector,
    [
        ZoomIn, ZoomOut, Fit, ActualSize, Previous, Next, Copy, Save, Close
    ]
);

const CONTEXT: &str = "CoverInspector";

pub fn bindings() -> Vec<KeyBinding> {
    let mut bindings = vec![
        KeyBinding::new("=", ZoomIn, Some(CONTEXT)),
        KeyBinding::new("+", ZoomIn, Some(CONTEXT)),
        KeyBinding::new("-", ZoomOut, Some(CONTEXT)),
        KeyBinding::new("0", Fit, Some(CONTEXT)),
        KeyBinding::new("1", ActualSize, Some(CONTEXT)),
        KeyBinding::new("left", Previous, Some(CONTEXT)),
        KeyBinding::new("right", Next, Some(CONTEXT)),
        KeyBinding::new("secondary-s", Save, Some(CONTEXT)),
        KeyBinding::new("escape", Close, Some(CONTEXT)),
        KeyBinding::new("secondary-c", Copy, Some(CONTEXT)),
    ];

    if !cfg!(target_os = "macos") {
        bindings.push(KeyBinding::new("ctrl-insert", Copy, Some(CONTEXT)));
    }

    bindings
}

const DEFAULT_SIZE: (f32, f32) = (720., 760.);

/// A key press or a button zooms by this much.
const KEY_STEP: f32 = 1.25;

/// Per wheel line. A notch is three lines on most systems, about a third bigger.
const WHEEL_STEP: f32 = 1.1;

/// The closest zoom, in screen pixels per image pixel.
const MAX_PIXEL_ZOOM: f32 = 16.0;

struct OpenInspector(WindowHandle<Root>, WeakEntity<CoverInspector>);

impl Global for OpenInspector {}

/// What the window opens on.
#[derive(Clone)]
pub enum Shown {
    Still(Arc<Image>),
    Clip(AnimatedCover),
}

/// Shows `shown` in the inspector, opening it or replacing what it shows and raising it.
/// `track` is the local file the picture came from, which lets the window step through that
/// file's other art.
pub fn open(player: EntityId, shown: Shown, track: Option<PathBuf>, cx: &mut App) {
    if let Some(OpenInspector(handle, inspector)) = cx.try_global::<OpenInspector>()
        && let Some(inspector) = inspector.upgrade()
    {
        let (handle, shown, track) = (*handle, shown.clone(), track.clone());
        let raised = handle.update(cx, |_, window, cx| {
            inspector.update(cx, |this, cx| this.show(player, shown, track, window, cx));
            window.activate_window();
        });
        if raised.is_ok() {
            return;
        }
    }

    let min = settings_ui::MIN_SIZE;
    let (width, height) = Settings::load()
        .windows
        .cover_inspector
        .filter(|s| s.width >= f32::from(min.width) && s.height >= f32::from(min.height))
        .map(|s| (s.width, s.height))
        .unwrap_or(DEFAULT_SIZE);
    let bounds = Bounds::centered(None, size(px(width), px(height)), cx);
    let made = std::rc::Rc::new(std::cell::RefCell::new(None));
    let handle = panel::open_child_window(
        cx,
        || rox_i18n::t!("cover-inspector-window-title"),
        bounds,
        Some(settings_ui::MIN_SIZE),
        {
            let made = made.clone();
            move |window, cx| {
                let inspector = cx.new(|cx| {
                    let mut this = CoverInspector::new(player, window, cx);
                    this.show(player, shown, track, window, cx);
                    this
                });
                *made.borrow_mut() = Some(inspector.downgrade());
                inspector
            }
        },
    );

    if let Some(inspector) = made.borrow_mut().take() {
        cx.set_global(OpenInspector(handle, inspector));
    }
}

enum Decoded {
    Pending,
    Failed,
    Ready(Arc<RenderImage>, [u32; 2]),
}

enum Art {
    Still(Arc<Image>, Decoded),
    /// The album's moving cover. The window's reel has its frames while it's the one shown.
    Clip(Clip),
}

enum Clip {
    Plays(AnimatedCover),
    /// A video, with no working ffmpeg to play it.
    NeedsFfmpeg(AnimatedCover),
    Failed(AnimatedCover),
}

impl Clip {
    fn of(found: Found) -> Option<Clip> {
        match found {
            Found::Nothing => None,
            Found::Plays(cover) => Some(Clip::Plays(cover)),
            Found::NeedsFfmpeg(cover) => Some(Clip::NeedsFfmpeg(cover)),
        }
    }

    fn cover(&self) -> &AnimatedCover {
        match self {
            Clip::Plays(cover) | Clip::NeedsFfmpeg(cover) | Clip::Failed(cover) => cover,
        }
    }
}

struct Picture {
    art: Art,
    /// The first kind that returned this image. Unknown until the track's art is read.
    kind: Option<ArtPick>,
}

impl Picture {
    fn still(image: Arc<Image>, kind: Option<ArtPick>) -> Self {
        Picture {
            art: Art::Still(image, Decoded::Pending),
            kind,
        }
    }

    fn clip(clip: Clip) -> Self {
        Picture {
            art: Art::Clip(clip),
            kind: None,
        }
    }

    fn is_clip(&self) -> bool {
        matches!(self.art, Art::Clip(_))
    }

    fn image_id(&self) -> Option<u64> {
        match &self.art {
            Art::Still(image, _) => Some(image.id()),
            Art::Clip(_) => None,
        }
    }

    fn into_decoded(self) -> Option<Arc<RenderImage>> {
        match self.art {
            Art::Still(_, Decoded::Ready(decoded, _)) => Some(decoded),
            _ => None,
        }
    }
}

/// Where the image sits in the view: `zoom` is view pixels per image pixel, `offset` the image's
/// top left corner in view pixels.
#[derive(Clone, Copy, Debug, PartialEq)]
struct Placement {
    zoom: f32,
    offset: [f32; 2],
}

struct Drag {
    from: [f32; 2],
    offset: [f32; 2],
}

pub struct CoverInspector {
    player: EntityId,
    track: Option<PathBuf>,
    pictures: Vec<Picture>,
    index: usize,
    /// Plays the clip while it's the picture shown.
    reel: Option<Reel>,
    placement: Option<Placement>,
    viewport: [f32; 2],
    /// Follows the window's size until the user zooms.
    fitted: bool,
    drag: Option<Drag>,
    generation: u64,
    focus: FocusHandle,
    _release: Subscription,
    _activation: Subscription,
}

impl CoverInspector {
    fn new(player: EntityId, window: &mut Window, cx: &mut Context<Self>) -> Self {
        rox_panel_api::windows::on_close(window, cx, |window, _| {
            let frame = window.window_bounds().get_bounds();
            Settings::update(move |s| {
                s.windows.cover_inspector = Some(LayoutSize {
                    width: frame.size.width.into(),
                    height: frame.size.height.into(),
                    ..Default::default()
                });
            });
            true
        });

        let _release = cx.on_release(|this, cx| {
            this.stop_reel(cx);
            for decoded in this.pictures.drain(..).filter_map(Picture::into_decoded) {
                cx.drop_image(decoded, None);
            }
        });

        let _activation = cx.observe_window_activation(window, |this, _, cx| this.recheck(cx));

        CoverInspector {
            player,
            track: None,
            pictures: Vec::new(),
            index: 0,
            reel: None,
            placement: None,
            viewport: [0.0; 2],
            fitted: true,
            drag: None,
            generation: 0,
            focus: cx.focus_handle(),
            _release,
            _activation,
        }
    }

    fn show(
        &mut self,
        player: EntityId,
        shown: Shown,
        track: Option<PathBuf>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.stop_reel(cx);
        for decoded in self.pictures.drain(..).filter_map(Picture::into_decoded) {
            cx.drop_image(decoded, Some(window));
        }

        self.player = player;
        self.pictures.push(match shown {
            Shown::Still(image) => Picture::still(image, None),
            Shown::Clip(cover) => Picture::clip(Clip::Plays(cover)),
        });
        self.index = 0;
        self.track = track.clone();
        self.generation += 1;
        self.refit();
        self.decode_current(cx);
        window.focus(&self.focus);
        cx.notify();

        if let Some(track) = track {
            self.gather(track, cx);
        }
    }

    /// Reads every kind of art the track holds, so the window can step through them.
    fn gather(&mut self, track: PathBuf, cx: &mut Context<Self>) {
        let generation = self.generation;

        cx.spawn(async move |this, cx| {
            let found = cx
                .background_executor()
                .spawn(async move { (art_of(&track), Found::beside(&track)) })
                .await;

            this.update(cx, |this, cx| {
                if this.generation != generation {
                    return;
                }

                let (stills, moving) = found;
                let mut pictures: Vec<Picture> = distinct(stills, |(_, image)| image.id())
                    .into_iter()
                    .map(|(kind, image)| Picture::still(image, Some(kind)))
                    .collect();
                if let Some(clip) = Clip::of(moving) {
                    let front = pictures
                        .iter()
                        .position(|picture| picture.kind == Some(ArtPick::Front));
                    pictures.insert(after(front), Picture::clip(clip));
                }

                let Some(shown) = this.current() else {
                    return;
                };
                let same = |picture: &Picture| match shown.is_clip() {
                    true => picture.is_clip(),
                    false => picture.image_id() == shown.image_id(),
                };
                let Some(at) = pictures.iter().position(same) else {
                    return;
                };

                // What's shown keeps its decode, and a clip that failed since stays failed.
                let current = this.pictures.swap_remove(this.index);
                pictures[at].art = current.art;

                this.pictures = pictures;
                this.index = at;
                cx.notify();
            })
            .ok();
        })
        .detach();
    }

    fn decode_current(&mut self, cx: &mut Context<Self>) {
        let Some(Picture {
            art: Art::Still(image, Decoded::Pending),
            ..
        }) = self.pictures.get(self.index)
        else {
            return;
        };

        let image = image.clone();
        let generation = self.generation;
        cx.spawn(async move |this, cx| {
            let decoded = cx
                .background_executor()
                .spawn({
                    let image = image.clone();
                    async move { decode(&image.bytes) }
                })
                .await;

            this.update(cx, |this, cx| {
                if this.generation != generation {
                    return;
                }
                let slot = this
                    .pictures
                    .iter_mut()
                    .find_map(|picture| match &mut picture.art {
                        Art::Still(held, slot) if held.id() == image.id() => Some(slot),
                        _ => None,
                    });
                let Some(slot) = slot else {
                    return;
                };

                *slot = match decoded {
                    Some((decoded, pixels)) => Decoded::Ready(decoded, pixels),
                    None => {
                        log::warn!("cover inspector: the image did not decode");
                        Decoded::Failed
                    }
                };
                cx.notify();
            })
            .ok();
        })
        .detach();
    }

    fn current(&self) -> Option<&Picture> {
        self.pictures.get(self.index)
    }

    /// What there is to draw, a clip's frame on show included.
    fn drawn(&self) -> Option<Arc<RenderImage>> {
        match &self.current()?.art {
            Art::Still(_, Decoded::Ready(decoded, _)) => Some(decoded.clone()),
            Art::Still(..) => None,
            Art::Clip(_) => self.reel.as_ref()?.face().shown(),
        }
    }

    fn pixels(&self) -> Option<[f32; 2]> {
        let size = match &self.current()?.art {
            Art::Still(_, Decoded::Ready(_, size)) => *size,
            Art::Still(..) => return None,
            Art::Clip(_) => pixel_size(self.drawn()?.as_ref()),
        };
        Some(size.map(|side| side as f32))
    }

    /// Keeps the reel in step with the picture shown. Call it from render only: each call lets
    /// the next frame come.
    fn turn_reel(&mut self, cx: &mut Context<Self>) {
        let cover = match self.current().map(|picture| &picture.art) {
            Some(Art::Clip(Clip::Plays(cover))) => cover.clone(),
            _ => return self.stop_reel(cx),
        };

        let reel = self
            .reel
            .get_or_insert_with(|| Reel::new(cover, clip::MAX_SIDE, cx.entity_id(), cx));
        // A held clip still needs its first frame.
        let held = rox_core::settings::reduce_motion() && reel.face().shown().is_some();
        reel.drew(!held, clip::MAX_SIDE);
    }

    /// Asks again for a video that had no working ffmpeg, which can be set up while this is open.
    fn recheck(&mut self, cx: &mut Context<Self>) {
        let waits = matches!(
            self.current(),
            Some(Picture {
                art: Art::Clip(Clip::NeedsFfmpeg(_)),
                ..
            })
        );
        let Some(track) = self.track.clone().filter(|_| waits) else {
            return;
        };

        cx.spawn(async move |this, cx| {
            let found = cx
                .background_executor()
                .spawn(async move { Found::beside(&track) })
                .await;

            this.update(cx, |this, cx| {
                let Found::Plays(cover) = found else {
                    return;
                };
                for picture in &mut this.pictures {
                    if let Art::Clip(clip) = &mut picture.art
                        && clip.cover() == &cover
                    {
                        *clip = Clip::Plays(cover.clone());
                        cx.notify();
                    }
                }
            })
            .ok();
        })
        .detach();
    }

    fn stop_reel(&mut self, cx: &mut App) {
        if let Some(reel) = self.reel.take() {
            reel.face().clear(cx);
        }
    }

    fn refit(&mut self) {
        self.fitted = true;
        self.placement = None;
        self.drag = None;
    }

    /// Brings the placement in line with the view the canvas was given, which only paint knows.
    /// The toolbar's zoom was drawn before this ran, so a change wants another frame.
    fn settle(&mut self, viewport: [f32; 2]) -> Option<(Placement, bool)> {
        let pixels = self.pixels()?;
        let resized = viewport != self.viewport;
        self.viewport = viewport;

        let placement = match self.placement {
            Some(placement) if !(resized && self.fitted) => Placement {
                offset: clamp_offset(pixels, viewport, placement.zoom, placement.offset),
                ..placement
            },
            _ => centered(pixels, viewport, fit_zoom(pixels, viewport)),
        };
        let rezoomed = self
            .placement
            .is_none_or(|before| before.zoom != placement.zoom);

        self.placement = Some(placement);
        Some((placement, rezoomed))
    }

    fn zoom_to(&mut self, zoom: f32, at: [f32; 2], one: f32, cx: &mut Context<Self>) {
        let (Some(pixels), Some(placement)) = (self.pixels(), self.placement) else {
            return;
        };

        let (low, high) = zoom_limits(fit_zoom(pixels, self.viewport), one);
        let zoom = zoom.clamp(low, high);
        self.placement = Some(zoom_about(placement, pixels, self.viewport, zoom, at));
        self.fitted = false;
        cx.notify();
    }

    fn zoom_by(&mut self, factor: f32, window: &Window, cx: &mut Context<Self>) {
        let Some(placement) = self.placement else {
            return;
        };

        let middle = [self.viewport[0] / 2.0, self.viewport[1] / 2.0];
        let one = 1.0 / window.scale_factor();
        self.zoom_to(placement.zoom * factor, middle, one, cx);
    }

    fn actual_size(&mut self, window: &Window, cx: &mut Context<Self>) {
        let middle = [self.viewport[0] / 2.0, self.viewport[1] / 2.0];
        let one = 1.0 / window.scale_factor();
        self.zoom_to(one, middle, one, cx);
    }

    fn fit(&mut self, cx: &mut Context<Self>) {
        self.refit();
        cx.notify();
    }

    fn step(&mut self, forward: bool, cx: &mut Context<Self>) {
        let count = self.pictures.len();
        if count < 2 {
            return;
        }

        self.index = if forward {
            (self.index + 1) % count
        } else {
            (self.index + count - 1) % count
        };
        self.refit();
        self.decode_current(cx);
        self.recheck(cx);
        cx.notify();
    }

    fn copy(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(picture) = self.current() else {
            return;
        };

        if let Art::Still(image, _) = &picture.art {
            cx.write_to_clipboard(ClipboardItem::new_image(image));
            rox_panel_api::toast::copied().show(window, cx);
            return;
        }

        let Some(frame) = self.drawn() else {
            return;
        };
        cx.spawn_in(window, async move |_, cx| {
            let image = cx
                .background_executor()
                .spawn(async move { png_of(&frame) })
                .await;

            match image {
                Ok(image) => {
                    cx.update(|window, cx| {
                        cx.write_to_clipboard(ClipboardItem::new_image(&image));
                        rox_panel_api::toast::copied().show(window, cx);
                    })
                    .ok();
                }
                Err(e) => log::warn!("cover inspector: copying the frame: {e}"),
            }
        })
        .detach();
    }

    /// Suggests the name rox reads back as folder art of the same kind.
    fn save(&mut self, cx: &mut Context<Self>) {
        let Some(picture) = self.current() else {
            return;
        };

        let (source, extension) = match &picture.art {
            Art::Still(image, _) => (
                Source::Bytes(image.clone()),
                rox_library::art::image_extension(&image.bytes)
                    .unwrap_or_else(|| extension(image.format)),
            ),
            Art::Clip(clip) => {
                let cover = clip.cover();
                (Source::File(cover.file.clone()), clip_extension(cover.kind))
            }
        };
        let file = format!("{}.{extension}", stem(picture.kind));
        let folder = self
            .track
            .as_deref()
            .and_then(Path::parent)
            .map(Path::to_path_buf)
            .or_else(dirs::home_dir)
            .unwrap_or_default();

        let rx = rox_core::desktop::prompt_for_new_path(
            cx,
            "cover inspector: save",
            &folder,
            Some(file.as_str()),
        );
        let background = cx.background_executor().clone();
        cx.spawn(async move |_, _| {
            let Ok(Ok(Some(path))) = rx.await else {
                return;
            };

            background
                .spawn(async move {
                    if let Err(e) = source.write(&path) {
                        log::warn!("cover inspector: saving to {}: {e}", path.display());
                    }
                })
                .await;
        })
        .detach();
    }

    fn info(&self) -> Vec<SharedString> {
        let Some(picture) = self.current() else {
            return Vec::new();
        };
        let mut parts: Vec<SharedString> = Vec::new();

        match picture.kind {
            _ if picture.is_clip() => parts.push(rox_i18n::t!("cover-animated")),
            Some(kind) => parts.push(kind_label(kind)),
            None => {}
        }
        if self.pictures.len() > 1 {
            parts.push(rox_i18n::t!(
                "cover-inspector-position",
                index = (self.index + 1) as u64,
                count = self.pictures.len() as u64
            ));
        }
        if let Some([w, h]) = self.pixels() {
            parts.push(rox_i18n::t!(
                "cover-inspector-pixels",
                width = w as u64,
                height = h as u64
            ));
        }

        let (format, bytes) = match &picture.art {
            Art::Still(image, _) => (format_name(image.format), image.bytes.len() as u64),
            Art::Clip(clip) => {
                let cover = clip.cover();
                (clip_format_name(cover.kind), cover.size.max(0) as u64)
            }
        };
        parts.push(format.into());
        parts.push(rox_core::fmt::fmt_bytes(bytes).into());
        parts
    }

    fn zoom_label(&self, window: &Window) -> Option<SharedString> {
        let placement = self.placement?;
        self.pixels()?;

        let percent = (placement.zoom * window.scale_factor() * 100.0).round() as u64;
        Some(rox_i18n::t!("cover-inspector-zoom", percent = percent))
    }

    fn stage(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let me = cx.entity().downgrade();
        let drawn = self.drawn();
        let dragging = self.drag.is_some();
        let trouble = match self.current().map(|picture| &picture.art) {
            Some(Art::Still(_, Decoded::Failed) | Art::Clip(Clip::Failed(_))) => {
                Some(rox_i18n::t!("cover-editor-not-decoded"))
            }
            Some(Art::Clip(Clip::NeedsFfmpeg(_))) => Some(reel::ffmpeg_note()),
            _ => None,
        };

        let needs_ffmpeg = matches!(
            self.current().map(|picture| &picture.art),
            Some(Art::Clip(Clip::NeedsFfmpeg(_)))
        );

        let surface = canvas(
            |bounds, window, _| window.insert_hitbox(bounds, HitboxBehavior::Normal),
            move |bounds, hitbox, window, cx| {
                let viewport = [f32::from(bounds.size.width), f32::from(bounds.size.height)];
                let settled = me
                    .update(cx, |this, _| this.settle(viewport))
                    .ok()
                    .flatten();
                if let Some((_, true)) = settled {
                    let id = me.entity_id();
                    window.on_next_frame(move |_, cx| cx.notify(id));
                }
                let placement = settled.map(|(placement, _)| placement);

                if let (Some(drawn), Some(placement)) = (drawn, placement) {
                    let [w, h] = [drawn.size(0).width.0, drawn.size(0).height.0];
                    let rect = Bounds {
                        origin: bounds.origin
                            + point(px(placement.offset[0]), px(placement.offset[1])),
                        size: size(px(w as f32 * placement.zoom), px(h as f32 * placement.zoom)),
                    };
                    window.with_content_mask(Some(ContentMask { bounds }), |window| {
                        let _ = window.paint_image(rect, Corners::default(), drawn, 0, false);
                    });

                    let movable = f32::from(rect.size.width) > viewport[0] + 0.5
                        || f32::from(rect.size.height) > viewport[1] + 0.5;
                    if dragging {
                        window.set_cursor_style(CursorStyle::ClosedHand, &hitbox);
                    } else if movable {
                        window.set_cursor_style(CursorStyle::OpenHand, &hitbox);
                    }
                }

                let local = move |at: gpui::Point<gpui::Pixels>| {
                    [
                        f32::from(at.x - bounds.origin.x),
                        f32::from(at.y - bounds.origin.y),
                    ]
                };

                let (hover, wheel) = (hitbox.clone(), me.clone());
                window.on_mouse_event(move |event: &ScrollWheelEvent, phase, window, cx| {
                    if !phase.bubble() || !hover.is_hovered(window) {
                        return;
                    }

                    let lines = match event.delta {
                        ScrollDelta::Lines(lines) => lines.y,
                        ScrollDelta::Pixels(pixels) => f32::from(pixels.y) / 20.0,
                    };
                    let one = 1.0 / window.scale_factor();
                    let at = local(event.position);
                    wheel
                        .update(cx, |this, cx| {
                            if let Some(placement) = this.placement {
                                this.zoom_to(placement.zoom * WHEEL_STEP.powf(lines), at, one, cx);
                            }
                        })
                        .ok();
                });

                let (hover, press) = (hitbox.clone(), me.clone());
                window.on_mouse_event(move |event: &MouseDownEvent, phase, window, cx| {
                    if !phase.bubble()
                        || event.button != MouseButton::Left
                        || !hover.is_hovered(window)
                    {
                        return;
                    }

                    let from = local(event.position);
                    press
                        .update(cx, |this, cx| {
                            let Some(placement) = this.placement else {
                                return;
                            };

                            this.drag = Some(Drag {
                                from,
                                offset: placement.offset,
                            });
                            cx.notify();
                        })
                        .ok();
                });

                let pan = me.clone();
                window.on_mouse_event(move |event: &MouseMoveEvent, phase, _, cx| {
                    if !phase.bubble() || event.pressed_button != Some(MouseButton::Left) {
                        return;
                    }

                    let at = local(event.position);
                    pan.update(cx, |this, cx| {
                        let (Some(drag), Some(pixels), Some(placement)) =
                            (&this.drag, this.pixels(), this.placement)
                        else {
                            return;
                        };

                        let moved = [
                            drag.offset[0] + at[0] - drag.from[0],
                            drag.offset[1] + at[1] - drag.from[1],
                        ];
                        let offset = clamp_offset(pixels, this.viewport, placement.zoom, moved);
                        if offset != placement.offset {
                            this.placement = Some(Placement {
                                offset,
                                ..placement
                            });
                            cx.notify();
                        }
                    })
                    .ok();
                });

                let release = me.clone();
                window.on_mouse_event(move |event: &MouseUpEvent, phase, _, cx| {
                    if !phase.bubble() || event.button != MouseButton::Left {
                        return;
                    }

                    release
                        .update(cx, |this, cx| {
                            if this.drag.take().is_some() {
                                cx.notify();
                            }
                        })
                        .ok();
                });
            },
        )
        .size_full();

        div()
            .flex_1()
            .min_h_0()
            .relative()
            .overflow_hidden()
            .bg(palette::bg_root())
            .child(surface)
            .when_some(trouble, |d, trouble| {
                d.child(
                    div()
                        .absolute()
                        .inset_0()
                        .flex()
                        .flex_col()
                        .items_center()
                        .justify_center()
                        .gap(tokens::SPACE_MD)
                        .p(tokens::SPACE_MD)
                        .text_center()
                        .text_color(palette::text_muted())
                        .child(trouble)
                        .when(needs_ffmpeg, |d| d.child(reel::setup_button())),
                )
            })
    }

    fn toolbar(&self, window: &Window, cx: &mut Context<Self>) -> Div {
        let steps = self.pictures.len() > 1;
        let ready = self.pixels().is_some();
        let copies = ready || !self.current().is_some_and(Picture::is_clip);

        div()
            .flex()
            .flex_row()
            .items_center()
            .gap(tokens::SPACE_SM)
            .px(tokens::SPACE_MD)
            .py(tokens::SPACE_SM)
            .flex_none()
            .border_t_1()
            .border_color(palette::border())
            .when(steps, |d| {
                d.child(
                    settings_ui::icon_button(
                        icons::CHEVRON_LEFT,
                        false,
                        cx.listener(|this, _, _, cx| this.step(false, cx)),
                    )
                    .keyed("cover-inspector-previous"),
                )
                .child(
                    settings_ui::icon_button(
                        icons::CHEVRON_RIGHT,
                        false,
                        cx.listener(|this, _, _, cx| this.step(true, cx)),
                    )
                    .keyed("cover-inspector-next"),
                )
            })
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .flex()
                    .flex_row()
                    .flex_wrap()
                    .gap_x(tokens::SPACE_MD)
                    .text_xs()
                    .text_color(palette::text_muted())
                    .children(
                        self.info()
                            .into_iter()
                            .map(|part| div().flex_none().child(part)),
                    ),
            )
            .child(
                div()
                    .flex_none()
                    .text_xs()
                    .text_color(palette::text_muted())
                    .children(self.zoom_label(window)),
            )
            .child(
                settings_ui::icon_button(
                    icons::MINUS,
                    !ready,
                    cx.listener(|this, _, window, cx| this.zoom_by(1.0 / KEY_STEP, window, cx)),
                )
                .keyed("cover-inspector-zoom-out"),
            )
            .child(
                settings_ui::icon_button(
                    icons::PLUS,
                    !ready,
                    cx.listener(|this, _, window, cx| this.zoom_by(KEY_STEP, window, cx)),
                )
                .keyed("cover-inspector-zoom-in"),
            )
            .child(settings_ui::small_button(
                rox_i18n::t!("cover-inspector-fit"),
                icons::MAXIMIZE,
                !ready,
                cx.listener(|this, _, _, cx| this.fit(cx)),
            ))
            .child(settings_ui::small_button(
                rox_i18n::t!("cover-inspector-actual-size"),
                icons::RATIO,
                !ready,
                cx.listener(|this, _, window, cx| this.actual_size(window, cx)),
            ))
            .child(settings_ui::small_button(
                rox_i18n::t!("cover-inspector-copy"),
                icons::COPY,
                !copies,
                cx.listener(|this, _, window, cx| this.copy(window, cx)),
            ))
            .child(settings_ui::small_button(
                rox_i18n::t!("cover-inspector-save"),
                icons::DOWNLOAD,
                false,
                cx.listener(|this, _, _, cx| this.save(cx)),
            ))
    }
}

impl Screen for CoverInspector {
    fn reel_failed(&mut self, _: &AnimatedCover, cx: &mut Context<Self>) {
        self.stop_reel(cx);
        for picture in &mut self.pictures {
            if let Art::Clip(clip) = &mut picture.art {
                *clip = Clip::Failed(clip.cover().clone());
            }
        }
        cx.notify();
    }
}

impl Render for CoverInspector {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        palette::note_focus(self.player, window.is_window_active(), cx);
        self.turn_reel(cx);
        let stage = self.stage(cx).into_any_element();
        let toolbar = self.toolbar(window, cx);
        let focus = self.focus.clone();

        panel::window_body(self.player, || {
            div()
                .size_full()
                .flex()
                .flex_col()
                .track_focus(&focus)
                .key_context(CONTEXT)
                .on_action(
                    cx.listener(|this, _: &ZoomIn, window, cx| this.zoom_by(KEY_STEP, window, cx)),
                )
                .on_action(cx.listener(|this, _: &ZoomOut, window, cx| {
                    this.zoom_by(1.0 / KEY_STEP, window, cx)
                }))
                .on_action(cx.listener(|this, _: &Fit, _, cx| this.fit(cx)))
                .on_action(
                    cx.listener(|this, _: &ActualSize, window, cx| this.actual_size(window, cx)),
                )
                .on_action(cx.listener(|this, _: &Previous, _, cx| this.step(false, cx)))
                .on_action(cx.listener(|this, _: &Next, _, cx| this.step(true, cx)))
                .on_action(cx.listener(|this, _: &Copy, window, cx| this.copy(window, cx)))
                .on_action(cx.listener(|this, _: &Save, _, cx| this.save(cx)))
                .on_action(
                    cx.listener(|_, _: &Close, window, cx| {
                        rox_panel_api::windows::close(window, cx)
                    }),
                )
                .bg(palette::bg_elevated())
                .text_color(palette::text_bright())
                .text_sm()
                .child(stage)
                .child(toolbar)
                .into_any_element()
        })
    }
}

/// Every kind of art the file returns, in `ArtPick` order. A kind the file lacks comes back as
/// the front cover or the folder's art, so the same image can turn up more than once.
fn art_of(track: &Path) -> Vec<(ArtPick, Arc<Image>)> {
    [
        ArtPick::Front,
        ArtPick::Disc,
        ArtPick::Back,
        ArtPick::Artist,
    ]
    .into_iter()
    .filter_map(|pick| {
        let (bytes, mime) = rox_library::art::cover_art_of(track, pick.kind())?;
        let format = ImageFormat::from_mime_type(&mime)?;
        Some((pick, Arc::new(Image::from_bytes(format, bytes))))
    })
    .collect()
}

/// Each image once, in the order found.
fn distinct<T>(found: Vec<T>, id: impl Fn(&T) -> u64) -> Vec<T> {
    let mut kept: Vec<T> = Vec::with_capacity(found.len());
    for item in found {
        if !kept.iter().any(|other| id(other) == id(&item)) {
            kept.push(item);
        }
    }

    kept
}

/// Where the moving cover goes: right behind the front one, or first without one.
fn after(front: Option<usize>) -> usize {
    front.map_or(0, |at| at + 1)
}

fn pixel_size(image: &RenderImage) -> [u32; 2] {
    let size = image.size(0);
    [size.width.0 as u32, size.height.0 as u32]
}

/// A frame as a picture the clipboard takes.
fn png_of(frame: &RenderImage) -> Result<Image, String> {
    let [width, height] = pixel_size(frame);
    let mut pixels = frame.as_bytes(0).ok_or("it has no pixels")?.to_vec();
    // Frames are the renderer's BGRA.
    for pixel in pixels.as_chunks_mut::<4>().0 {
        pixel.swap(0, 2);
    }

    let mut png = std::io::Cursor::new(Vec::new());
    image::RgbaImage::from_raw(width, height, pixels)
        .ok_or("its size is off")?
        .write_to(&mut png, image::ImageFormat::Png)
        .map_err(|e| e.to_string())?;
    Ok(Image::from_bytes(ImageFormat::Png, png.into_inner()))
}

/// What Save writes.
enum Source {
    Bytes(Arc<Image>),
    File(PathBuf),
}

impl Source {
    fn write(&self, to: &Path) -> std::io::Result<()> {
        match self {
            Source::Bytes(image) => std::fs::write(to, &image.bytes),
            Source::File(from) => copy_file(from, to),
        }
    }
}

/// The name Save suggests is often the file itself. Copied straight onto itself, or onto a link
/// to it, a file is cut to nothing first, so the copy is made beside it and moved into place.
fn copy_file(from: &Path, to: &Path) -> std::io::Result<()> {
    let mut beside = to.as_os_str().to_owned();
    beside.push(format!(".{}.part", std::process::id()));
    let beside = PathBuf::from(beside);

    let copied = std::fs::copy(from, &beside).and_then(|_| std::fs::rename(&beside, to));
    if copied.is_err() {
        let _ = std::fs::remove_file(&beside);
    }
    copied
}

fn decode(bytes: &[u8]) -> Option<(Arc<RenderImage>, [u32; 2])> {
    let mut pixels = image::load_from_memory(bytes).ok()?.into_rgba8();
    let size = [pixels.width(), pixels.height()];
    if size[0] == 0 || size[1] == 0 {
        return None;
    }

    // The renderer's BGRA, the same swizzle gpui's own decode does.
    for pixel in pixels.as_chunks_mut::<4>().0 {
        pixel.swap(0, 2);
    }

    Some((Arc::new(RenderImage::new(vec![Frame::new(pixels)])), size))
}

fn fit_zoom(image: [f32; 2], view: [f32; 2]) -> f32 {
    (view[0] / image[0]).min(view[1] / image[1])
}

/// Zoom never goes past the fit or 1:1, whichever is smaller, and never closer than
/// `MAX_PIXEL_ZOOM` screen pixels per image pixel unless the fit itself is.
fn zoom_limits(fit: f32, one: f32) -> (f32, f32) {
    (fit.min(one), (one * MAX_PIXEL_ZOOM).max(fit))
}

fn centered(image: [f32; 2], view: [f32; 2], zoom: f32) -> Placement {
    Placement {
        zoom,
        offset: clamp_offset(image, view, zoom, [0.0; 2]),
    }
}

/// An axis the image covers keeps its edges outside the view, and one it doesn't is centered.
fn clamp_offset(image: [f32; 2], view: [f32; 2], zoom: f32, offset: [f32; 2]) -> [f32; 2] {
    let axis = |i: usize| {
        let extent = image[i] * zoom;
        if extent <= view[i] {
            (view[i] - extent) / 2.0
        } else {
            offset[i].clamp(view[i] - extent, 0.0)
        }
    };

    [axis(0), axis(1)]
}

/// Keeps the image point under `at` where it is.
fn zoom_about(
    placement: Placement,
    image: [f32; 2],
    view: [f32; 2],
    zoom: f32,
    at: [f32; 2],
) -> Placement {
    let ratio = zoom / placement.zoom;
    let offset = [
        at[0] - (at[0] - placement.offset[0]) * ratio,
        at[1] - (at[1] - placement.offset[1]) * ratio,
    ];

    Placement {
        zoom,
        offset: clamp_offset(image, view, zoom, offset),
    }
}

fn kind_label(kind: ArtPick) -> SharedString {
    match kind {
        ArtPick::Front => rox_i18n::t!("cover-art-front"),
        ArtPick::Disc => rox_i18n::t!("cover-art-disc"),
        ArtPick::Back => rox_i18n::t!("cover-art-back"),
        ArtPick::Artist => rox_i18n::t!("head-piece-artist"),
    }
}

/// The folder-art names rox reads each kind from.
fn stem(kind: Option<ArtPick>) -> &'static str {
    match kind {
        None | Some(ArtPick::Front) => "cover",
        Some(ArtPick::Disc) => "disc",
        Some(ArtPick::Back) => "back",
        Some(ArtPick::Artist) => "artist",
    }
}

fn extension(format: ImageFormat) -> &'static str {
    match format {
        ImageFormat::Png => "png",
        ImageFormat::Jpeg => "jpg",
        ImageFormat::Webp => "webp",
        ImageFormat::Gif => "gif",
        ImageFormat::Svg => "svg",
        ImageFormat::Bmp => "bmp",
        ImageFormat::Tiff => "tiff",
    }
}

fn clip_extension(kind: Moving) -> &'static str {
    match kind {
        Moving::Webp => "webp",
        Moving::Png => "png",
        Moving::Gif => "gif",
        Moving::Mp4 => "mp4",
        Moving::Webm => "webm",
    }
}

fn clip_format_name(kind: Moving) -> &'static str {
    match kind {
        Moving::Webp => "WebP",
        Moving::Png => "PNG",
        Moving::Gif => "GIF",
        Moving::Mp4 => "MP4",
        Moving::Webm => "WebM",
    }
}

fn format_name(format: ImageFormat) -> &'static str {
    match format {
        ImageFormat::Png => "PNG",
        ImageFormat::Jpeg => "JPEG",
        ImageFormat::Webp => "WebP",
        ImageFormat::Gif => "GIF",
        ImageFormat::Svg => "SVG",
        ImageFormat::Bmp => "BMP",
        ImageFormat::Tiff => "TIFF",
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn near(a: f32, b: f32) -> bool {
        (a - b).abs() < 1e-3
    }

    #[test]
    fn the_fit_is_the_tighter_axis() {
        assert!(near(fit_zoom([1000.0, 500.0], [500.0, 500.0]), 0.5));
        assert!(near(fit_zoom([500.0, 1000.0], [500.0, 400.0]), 0.4));
        assert!(near(fit_zoom([100.0, 100.0], [400.0, 300.0]), 3.0));
    }

    #[test]
    fn a_fitted_image_sits_in_the_middle() {
        let placement = centered([1000.0, 500.0], [500.0, 500.0], 0.5);
        assert_eq!(placement.offset, [0.0, 125.0]);
    }

    #[test]
    fn zooming_keeps_the_point_under_the_pointer() {
        let image = [1000.0, 1000.0];
        let view = [500.0, 500.0];
        let fitted = centered(image, view, 0.5);
        let at = [100.0, 300.0];

        let under = |p: Placement| {
            [
                (at[0] - p.offset[0]) / p.zoom,
                (at[1] - p.offset[1]) / p.zoom,
            ]
        };
        let before = under(fitted);
        let zoomed = zoom_about(fitted, image, view, 2.0, at);
        let after = under(zoomed);

        assert!(near(zoomed.zoom, 2.0));
        assert!(near(before[0], after[0]) && near(before[1], after[1]));
    }

    #[test]
    fn a_pan_stops_at_the_image_edge() {
        let image = [1000.0, 1000.0];
        let view = [500.0, 400.0];

        assert_eq!(clamp_offset(image, view, 1.0, [50.0, 50.0]), [0.0, 0.0]);
        assert_eq!(
            clamp_offset(image, view, 1.0, [-900.0, -900.0]),
            [-500.0, -600.0]
        );
        assert_eq!(
            clamp_offset(image, view, 1.0, [-120.0, -30.0]),
            [-120.0, -30.0]
        );
    }

    #[test]
    fn an_axis_the_image_does_not_fill_stays_centered() {
        let offset = clamp_offset([1000.0, 200.0], [500.0, 400.0], 1.0, [-100.0, -50.0]);
        assert_eq!(offset, [-100.0, 100.0]);
    }

    #[test]
    fn zoom_stops_at_the_fit_and_far_past_one_to_one() {
        assert_eq!(zoom_limits(0.5, 1.0), (0.5, MAX_PIXEL_ZOOM));
        assert_eq!(zoom_limits(3.0, 1.0), (1.0, MAX_PIXEL_ZOOM));
        assert_eq!(zoom_limits(40.0, 1.0), (1.0, 40.0));
        assert_eq!(zoom_limits(0.5, 0.5), (0.5, MAX_PIXEL_ZOOM * 0.5));
    }

    #[test]
    fn stepping_goes_through_each_image_once_in_pick_order() {
        let found = vec![
            (ArtPick::Front, 1),
            (ArtPick::Disc, 1),
            (ArtPick::Back, 2),
            (ArtPick::Artist, 3),
        ];
        let kept = distinct(found, |(_, id)| *id);

        let kinds: Vec<_> = kept.iter().map(|(kind, _)| *kind).collect();
        assert!(kinds == [ArtPick::Front, ArtPick::Back, ArtPick::Artist]);
    }

    #[test]
    fn the_moving_cover_comes_right_after_the_front_one() {
        assert_eq!(after(Some(0)), 1);
        assert_eq!(after(None), 0, "an album with only a video opens on it");
    }

    #[test]
    fn a_clip_saved_over_itself_stays_whole() {
        let folder = tempfile::tempdir().unwrap();
        let clip = folder.path().join("cover.mp4");
        std::fs::write(&clip, b"frames").unwrap();

        copy_file(&clip, &clip).unwrap();
        assert_eq!(std::fs::read(&clip).unwrap(), b"frames");

        let other = folder.path().join("other.mp4");
        copy_file(&clip, &other).unwrap();
        assert_eq!(std::fs::read(&other).unwrap(), b"frames");
        assert_eq!(std::fs::read_dir(folder.path()).unwrap().count(), 2);

        assert!(copy_file(&folder.path().join("gone.mp4"), &other).is_err());
        assert_eq!(std::fs::read(&other).unwrap(), b"frames");
    }

    #[test]
    fn a_copied_frame_keeps_its_colors() {
        let blue_in_bgra = image::RgbaImage::from_pixel(2, 1, image::Rgba([255, 0, 0, 255]));
        let frame = RenderImage::new(vec![Frame::new(blue_in_bgra)]);

        let png = png_of(&frame).unwrap();
        let back = image::load_from_memory(&png.bytes).unwrap().into_rgba8();
        assert_eq!(back.dimensions(), (2, 1));
        assert_eq!(back.get_pixel(0, 0).0, [0, 0, 255, 255]);
    }
}
