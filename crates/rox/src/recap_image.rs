//! The year in review as one image. The window draws the page tile by tile at a sharp scale,
//! each tile is read back from a frame that is never presented, and the tiles are stitched into
//! one picture of the whole page. A tile is never larger than the window, so the GPU's own
//! texture limit never comes into it.

use gpui::FrameCapture;
use image::RgbaImage;

/// The scale the image is drawn at when the display's own is lower.
pub const SHARP_SCALE: f32 = 2.;

/// The longest side the image may have, in pixels. A taller page is drawn at a lower scale.
pub const MAX_SIDE: f32 = 16_384.;

/// How the page is cut into tiles at one scale.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Plan {
    /// The page's size in logical pixels.
    pub page: (f32, f32),
    /// Device pixels per logical pixel in the image.
    pub scale: f32,
    /// What the window's scale is multiplied by to draw at `scale`.
    pub boost: f32,
}

impl Plan {
    /// `display` is the window's scale before any boost.
    pub fn new(page_w: f32, page_h: f32, display: f32) -> Plan {
        let display = if display > 0. { display } else { 1. };
        let longest = page_w.max(page_h).max(1.);
        let scale = display.max(SHARP_SCALE).min(MAX_SIDE / longest);

        Plan {
            page: (page_w, page_h),
            scale,
            boost: scale / display,
        }
    }

    /// The image's size in pixels.
    pub fn size(&self) -> (u32, u32) {
        (
            (self.page.0 * self.scale).ceil() as u32,
            (self.page.1 * self.scale).ceil() as u32,
        )
    }

    /// Where the page sits under the window for each tile, in logical pixels, for a window
    /// showing `view` logical pixels at the boosted scale. Row by row, top first.
    pub fn tiles(&self, view: (f32, f32)) -> Vec<(f32, f32)> {
        let xs = offsets(self.page.0, view.0);
        let ys = offsets(self.page.1, view.1);

        ys.iter()
            .flat_map(|&y| xs.iter().map(move |&x| (x, y)))
            .collect()
    }

    /// A tile's top left corner in the image.
    pub fn at(&self, tile: (f32, f32)) -> (u32, u32) {
        (
            (tile.0 * self.scale).round() as u32,
            (tile.1 * self.scale).round() as u32,
        )
    }
}

/// Offsets that cover `total` in steps of `span`. The last one is pulled back so its tile ends
/// on the page's edge instead of past it.
fn offsets(total: f32, span: f32) -> Vec<f32> {
    if span >= total || span < 1. {
        return vec![0.];
    }

    let step = span.floor();
    let last = total - span;
    let mut out = Vec::new();
    let mut at = 0.;
    while at < last {
        out.push(at);
        at += step;
    }
    out.push(last);

    out
}

/// The part of a frame the page shows through, in device pixels. A window drawing its own
/// titlebar keeps the page below it.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Region {
    pub origin: (u32, u32),
    pub size: (u32, u32),
}

#[cfg(test)]
impl Region {
    /// All of a frame.
    pub fn whole(frame: &FrameCapture) -> Region {
        Region {
            origin: (0, 0),
            size: (frame.width, frame.height),
        }
    }
}

/// Copies the page's part of a tile's frame into the image with its top left at `at`. Whatever
/// falls past the image's edge is the window's background around the page, and is left out.
pub fn stitch(image: &mut RgbaImage, frame: &FrameCapture, part: Region, at: (u32, u32)) {
    let (width, height) = image.dimensions();
    if at.0 >= width || at.1 >= height {
        return;
    }
    if part.origin.0 >= frame.width || part.origin.1 >= frame.height {
        return;
    }

    let cols = part
        .size
        .0
        .min(frame.width - part.origin.0)
        .min(width - at.0) as usize;
    let rows = part
        .size
        .1
        .min(frame.height - part.origin.1)
        .min(height - at.1) as usize;
    let src_stride = frame.width as usize * 4;
    let dst_stride = width as usize * 4;
    let buffer: &mut [u8] = image;

    for row in 0..rows {
        let src = (part.origin.1 as usize + row) * src_stride + part.origin.0 as usize * 4;
        let dst = (at.1 as usize + row) * dst_stride + at.0 as usize * 4;
        buffer[dst..dst + cols * 4].copy_from_slice(&frame.rgba[src..src + cols * 4]);
    }
}

pub fn encode_png(image: &RgbaImage) -> Result<Vec<u8>, String> {
    let mut png = Vec::new();
    image
        .write_to(&mut std::io::Cursor::new(&mut png), image::ImageFormat::Png)
        .map_err(|e| e.to_string())?;

    Ok(png)
}

/// The name the save dialog suggests for the image of a span: a year, a month as `2026-08`, a
/// day as `2026-08-31`, or `all-years`.
pub fn file_name(span: &str) -> String {
    format!("rox-{span}.png")
}

#[cfg(test)]
mod tests {
    use super::*;

    fn frame(width: u32, height: u32, seed: u8) -> FrameCapture {
        let rgba = (0..width * height)
            .flat_map(|i| [seed, (i % 251) as u8, (i / 7 % 253) as u8, 255])
            .collect();

        FrameCapture {
            width,
            height,
            rgba,
        }
    }

    #[test]
    fn a_frame_comes_back_from_the_png_as_the_same_pixels() {
        let shot = frame(13, 7, 40);
        let mut image = RgbaImage::new(13, 7);
        stitch(&mut image, &shot, Region::whole(&shot), (0, 0));

        let png = encode_png(&image).unwrap();
        let back = image::load_from_memory_with_format(&png, image::ImageFormat::Png)
            .unwrap()
            .to_rgba8();

        assert_eq!(back.dimensions(), (13, 7));
        assert_eq!(back.into_raw(), shot.rgba);
    }

    #[test]
    fn tiles_land_where_the_page_was_under_the_window() {
        // A 10 by 6 page at scale 1 seen through a 4 by 4 window.
        let plan = Plan {
            page: (10., 6.),
            scale: 1.,
            boost: 1.,
        };
        let tiles = plan.tiles((4., 4.));
        assert_eq!(
            tiles,
            [(0., 0.), (4., 0.), (6., 0.), (0., 2.), (4., 2.), (6., 2.)]
        );

        // Each tile is the page itself, so the stitched image is the page whatever the overlap.
        let page = frame(10, 6, 9);
        let mut image = RgbaImage::new(10, 6);
        for &tile in &tiles {
            let (x, y) = plan.at(tile);
            let mut window = frame(4, 4, 0);
            for row in 0..4 {
                let src = ((y + row) * 10 + x) as usize * 4;
                let dst = (row * 4) as usize * 4;
                window.rgba[dst..dst + 16].copy_from_slice(&page.rgba[src..src + 16]);
            }
            stitch(&mut image, &window, Region::whole(&window), (x, y));
        }

        assert_eq!(image.into_raw(), page.rgba);
    }

    #[test]
    fn a_window_wider_than_the_page_leaves_its_margin_out() {
        let mut image = RgbaImage::new(3, 2);
        let wide = frame(5, 4, 7);
        stitch(&mut image, &wide, Region::whole(&wide), (0, 0));

        assert_eq!(image.get_pixel(2, 1).0, [7, 7, 1, 255]);
    }

    #[test]
    fn a_titlebar_over_the_page_stays_out_of_the_image() {
        // A 6 by 5 window whose top two rows are its own titlebar, seed 1, over a page, seed 2.
        let mut window = frame(6, 5, 2);
        for pixel in window.rgba[..6 * 2 * 4].as_chunks_mut::<4>().0 {
            pixel[0] = 1;
        }
        let part = Region {
            origin: (0, 2),
            size: (6, 3),
        };

        let mut image = RgbaImage::new(6, 6);
        stitch(&mut image, &window, part, (0, 0));
        stitch(&mut image, &window, part, (0, 3));

        assert!(
            image.pixels().all(|p| p.0[0] == 2),
            "no titlebar row came in"
        );
        assert_eq!(image.get_pixel(0, 0).0, image.get_pixel(0, 3).0);
        assert_eq!(*image.get_pixel(1, 0), {
            let at = (2 * 6 + 1) * 4;
            image::Rgba([2, window.rgba[at + 1], window.rgba[at + 2], 255])
        });
    }

    #[test]
    fn a_part_past_the_frame_copies_nothing() {
        let mut image = RgbaImage::new(4, 4);
        let shot = frame(4, 4, 5);
        let part = Region {
            origin: (4, 0),
            size: (4, 4),
        };
        stitch(&mut image, &shot, part, (0, 0));

        assert!(image.pixels().all(|p| p.0 == [0, 0, 0, 0]));
    }

    #[test]
    fn the_image_is_sharp_and_stops_at_the_longest_side() {
        let low = Plan::new(760., 2400., 1.);
        assert_eq!(low.scale, 2.);
        assert_eq!(low.boost, 2.);
        assert_eq!(low.size(), (1520, 4800));

        let high = Plan::new(760., 2400., 3.);
        assert_eq!((high.scale, high.boost), (3., 1.));

        let tall = Plan::new(760., 10_000., 1.);
        assert!(tall.size().1 <= MAX_SIDE as u32);
        assert!(tall.boost < 2.);
    }

    #[test]
    fn a_saved_image_reads_back_whole() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join(file_name("2025"));
        let mut image = RgbaImage::new(6, 9);
        let whole = frame(6, 9, 3);
        stitch(&mut image, &whole, Region::whole(&whole), (0, 0));

        std::fs::write(&path, encode_png(&image).unwrap()).unwrap();
        let back = image::open(&path).unwrap().to_rgba8();

        assert_eq!(back.dimensions(), (6, 9));
        assert_eq!(back.into_raw(), image.into_raw());
    }
}
