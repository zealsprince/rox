//! The tiles' pictures, resampled to the size they're drawn at. gpui samples a texture with no
//! mipmaps, so a picture drawn at a third of its pixels shows only some of them.

use std::collections::HashMap;
use std::sync::Arc;
use std::time::Duration;

use gpui::{Context, RenderImage, SharedString, Task};

use super::tile;

/// How long a new tile width has to hold before the pictures are made again at it.
const SETTLE: Duration = Duration::from_millis(120);

/// The same on opening, when the first layout measures the grid.
const FIRST_SETTLE: Duration = Duration::from_millis(32);

/// Each job holds a whole decoded picture until it's resampled.
const JOBS: usize = 3;

#[derive(Default)]
struct Slot {
    /// The picture and the aspect of the one it came from.
    ready: Option<(Arc<RenderImage>, f32)>,
    /// The width its last job was for.
    made_at: Option<Across>,
    failed: bool,
}

/// A tile's width, and the screen's pixels per one of its own.
#[derive(Clone, Copy, Debug, PartialEq)]
struct Across {
    width: f32,
    scale: f32,
}

impl Across {
    /// The pixels a picture of this size is drawn at, or its own size where it's drawn larger.
    fn fit(self, (width, height): (u32, u32)) -> (u32, u32) {
        let drawn = tile::drawn(self.width, width as f32 / height.max(1) as f32);
        let across = (drawn.0 * self.scale).round() as u32;
        let down = (drawn.1 * self.scale).round() as u32;

        if across >= width || down >= height {
            (width, height)
        } else {
            (across.max(1), down.max(1))
        }
    }
}

#[derive(Default)]
pub(super) struct TilePictures {
    slots: HashMap<SharedString, Slot>,
    /// The width on screen, and the one pictures are made at. They differ while a resize runs.
    seen: Option<Across>,
    settled: Option<Across>,
    settling: Option<Task<()>>,
    running: usize,
}

pub(super) enum Shot {
    Ready(Arc<RenderImage>, f32),
    Loading,
    Failed,
}

impl TilePictures {
    pub(super) fn new(cx: &mut Context<Self>) -> Self {
        cx.on_release(|this, cx| {
            for (image, _) in this.slots.drain().filter_map(|(_, slot)| slot.ready) {
                cx.drop_image(image, None);
            }
        })
        .detach();

        TilePictures::default()
    }

    pub(super) fn measure(&mut self, width: f32, scale: f32, cx: &mut Context<Self>) {
        let across = Across { width, scale };
        if self.seen == Some(across) {
            return;
        }
        self.seen = Some(across);

        let wait = match self.settled {
            Some(_) => SETTLE,
            None => FIRST_SETTLE,
        };
        self.settling = Some(cx.spawn(async move |this, cx| {
            cx.background_executor().timer(wait).await;
            this.update(cx, |this, cx| {
                this.settled = this.seen;
                cx.notify();
            })
            .ok();
        }));
    }

    /// The picture as last made. One made for another width is shown until its replacement is
    /// ready.
    pub(super) fn get(
        &mut self,
        key: SharedString,
        read: impl FnOnce() -> Result<Vec<u8>, String> + Send + 'static,
        cx: &mut Context<Self>,
    ) -> Shot {
        let slot = self.slots.entry(key.clone()).or_default();
        let shot = match &slot.ready {
            Some((image, aspect)) => Shot::Ready(image.clone(), *aspect),
            None if slot.failed => Shot::Failed,
            None => Shot::Loading,
        };

        let Some(across) = self.settled else {
            return shot;
        };
        if slot.failed || slot.made_at == Some(across) || self.running >= JOBS {
            return shot;
        }

        slot.made_at = Some(across);
        self.running += 1;

        let making = cx.background_executor().spawn(async move {
            read().and_then(|bytes| {
                crate::previews::render_image_at(&bytes, |source| across.fit(source))
            })
        });
        cx.spawn(async move |this, cx| {
            let made = making.await;
            this.update(cx, |this, cx| this.landed(key, made, cx)).ok();
        })
        .detach();

        shot
    }

    fn landed(
        &mut self,
        key: SharedString,
        made: Result<(Arc<RenderImage>, f32), String>,
        cx: &mut Context<Self>,
    ) {
        self.running -= 1;

        let slot = self.slots.entry(key).or_default();
        let was = match made {
            Ok(ready) => slot.ready.replace(ready),
            Err(e) => {
                log::warn!("workspaces window: skipping a preview: {e}");
                slot.failed = true;
                None
            }
        };
        if let Some((image, _)) = was {
            cx.drop_image(image, None);
        }

        cx.notify();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const SHIPPED: (u32, u32) = (1416, 876);

    #[test]
    fn a_picture_is_made_at_the_pixels_it_is_drawn_at() {
        let at = |width, scale| Across { width, scale }.fit(SHIPPED);

        assert_eq!(at(340., 1.), (340, 210));
        assert_eq!(at(340., 2.), (680, 420));

        // Wider than the frame: its height fills the frame and its sides are cut.
        let wide = Across {
            width: 320.,
            scale: 1.,
        };
        assert_eq!(wide.fit((3600, 900)), (720, 180));
    }

    #[test]
    fn a_picture_is_never_made_larger_than_it_came() {
        let across = Across {
            width: 900.,
            scale: 2.,
        };
        assert_eq!(across.fit(SHIPPED), SHIPPED);
        assert_eq!(across.fit((8, 8)), (8, 8));
    }

    /// Bilinear sampling of a one pixel checkerboard lands on black or white by chance.
    #[test]
    fn detail_finer_than_the_drawn_pixels_averages_out() {
        let checks = image::RgbaImage::from_fn(300, 150, |x, y| match (x + y) % 2 {
            0 => image::Rgba([255; 4]),
            _ => image::Rgba([0, 0, 0, 255]),
        });
        let mut png = std::io::Cursor::new(Vec::new());
        checks.write_to(&mut png, image::ImageFormat::Png).unwrap();

        let (made, aspect) =
            crate::previews::render_image_at(png.get_ref(), |_| (100, 50)).expect("it decodes");
        assert_eq!(aspect, 2.);
        assert_eq!(made.size(0).width.0, 100);

        // The outermost pixels have half their neighbours missing.
        let pixels = made.as_bytes(0).unwrap();
        for y in 2..48 {
            for x in 2..98 {
                let value = pixels[(y * 100 + x) * 4];
                assert!((96..=160).contains(&value), "{value} at {x}, {y}");
            }
        }
    }
}
