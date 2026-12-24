use std::collections::HashMap;
use std::path::Path;
use std::sync::Arc;

use gpui::{Context, RenderImage, SharedString, Task};
use image::imageops::FilterType;
use rox_core::settings::{Asset, AssetKind, IconsView, Settings, assets};

/// The most a preview is decoded to, twice a tile's usual width.
const MAX_W: u32 = 288;
const MAX_H: u32 = 162;

/// What a workspace file shows of itself.
#[derive(Clone)]
pub(super) enum Preview {
    Pending,
    Picture {
        image: Arc<RenderImage>,
        /// The file's own size in pixels.
        size: [u32; 2],
    },
    Font {
        family: SharedString,
    },
    Failed,
}

/// A replaced file keeps its id, so the hash tells the two apart.
type Key = (String, String);

fn key(asset: &Asset) -> Key {
    (asset.id.clone(), asset.sha256.clone())
}

/// The previews behind the workspace's Assets list, read off the main thread and freed with the
/// window.
pub(super) struct AssetPreviews {
    pub(super) view: IconsView,
    read: HashMap<Key, Preview>,
    reading: Option<Task<()>>,
}

impl AssetPreviews {
    pub(super) fn new(cx: &mut Context<Self>) -> Self {
        cx.on_release(|this, cx| {
            for (_, preview) in this.read.drain() {
                if let Preview::Picture { image, .. } = preview {
                    cx.drop_image(image, None);
                }
            }
        })
        .detach();

        AssetPreviews {
            view: Settings::load().windows.assets,
            read: HashMap::new(),
            reading: None,
        }
    }

    pub(super) fn set_view(&mut self, view: IconsView, cx: &mut Context<Self>) {
        if self.view == view {
            return;
        }

        self.view = view;
        Settings::update(move |s| s.windows.assets = view);
        cx.notify();
    }

    pub(super) fn get(&self, asset: &Asset) -> Preview {
        self.read
            .get(&key(asset))
            .cloned()
            .unwrap_or(Preview::Pending)
    }

    /// Reads what the table holds and hasn't been read, and frees what has left it.
    pub(super) fn sync(&mut self, cx: &mut Context<Self>) {
        if self.reading.is_some() {
            return;
        }

        let table = assets::all();
        let gone: Vec<Key> = self
            .read
            .keys()
            .filter(|(id, sha)| !table.iter().any(|a| a.id == *id && a.sha256 == *sha))
            .cloned()
            .collect();
        for key in gone {
            if let Some(Preview::Picture { image, .. }) = self.read.remove(&key) {
                cx.drop_image(image, None);
            }
        }

        let wanted: Vec<Asset> = table
            .into_iter()
            .filter(|asset| asset.kind != AssetKind::Svg && !self.read.contains_key(&key(asset)))
            .collect();
        if wanted.is_empty() {
            return;
        }

        self.reading = Some(cx.spawn(async move |this, cx| {
            for asset in wanted {
                let key = key(&asset);
                let preview = cx
                    .background_executor()
                    .spawn(async move { read(&asset) })
                    .await;

                let kept = this.update(cx, |this, cx| {
                    this.read.insert(key, preview);
                    cx.notify();
                });
                if kept.is_err() {
                    return;
                }
            }

            // Another pass picks up what was added meanwhile.
            this.update(cx, |this, cx| {
                this.reading = None;
                cx.notify();
            })
            .ok();
        }));
    }
}

fn read(asset: &Asset) -> Preview {
    let Some(path) = assets::path(asset) else {
        return Preview::Failed;
    };

    let preview = match asset.kind {
        AssetKind::Image => picture(&path),
        AssetKind::Font => family(&path).map(|family| Preview::Font {
            family: family.into(),
        }),
        AssetKind::Svg => None,
    };
    preview.unwrap_or(Preview::Failed)
}

fn picture(path: &Path) -> Option<Preview> {
    let pixels = image::ImageReader::open(path)
        .ok()?
        .with_guessed_format()
        .ok()?
        .decode()
        .ok()?;
    let size = [pixels.width(), pixels.height()];
    let [w, h] = fit(size)?;

    // Pixel art keeps hard edges when it grows.
    let filter = if w > size[0] {
        FilterType::Nearest
    } else {
        FilterType::Triangle
    };
    let mut pixels = if [w, h] == size {
        pixels.into_rgba8()
    } else {
        pixels.resize_exact(w, h, filter).into_rgba8()
    };

    // The renderer's BGRA, the same swizzle gpui's own decode does.
    for pixel in pixels.as_chunks_mut::<4>().0 {
        pixel.swap(0, 2);
    }

    Some(Preview::Picture {
        image: Arc::new(RenderImage::new(vec![image::Frame::new(pixels)])),
        size,
    })
}

/// The size a preview is kept at: a large picture shrunk into the box, a small one grown by a
/// whole number so its pixels stay square.
fn fit([w, h]: [u32; 2]) -> Option<[u32; 2]> {
    if w == 0 || h == 0 {
        return None;
    }

    let grow = (MAX_W / w).min(MAX_H / h);
    if grow >= 1 {
        return Some([w * grow, h * grow]);
    }

    let shrink = (MAX_W as f32 / w as f32).min(MAX_H as f32 / h as f32);
    let side = |side: u32| ((side as f32 * shrink).round() as u32).max(1);
    Some([side(w), side(h)])
}

fn family(path: &Path) -> Option<String> {
    let mut fonts = fontdb::Database::new();
    fonts.load_font_file(path).ok()?;

    let face = fonts.faces().next()?;
    face.families.first().map(|(name, _)| name.clone())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_sprite_grows_whole_and_a_backdrop_shrinks_into_the_box() {
        assert_eq!(fit([16, 16]), Some([160, 160]));
        assert_eq!(fit([200, 100]), Some([200, 100]));
        assert_eq!(fit([2880, 1620]), Some([288, 162]));
        assert_eq!(fit([10_000, 2]), Some([288, 1]));
        assert_eq!(fit([0, 9]), None);
    }

    #[test]
    fn a_picture_reports_the_files_own_size() {
        let tmp = tempfile::tempdir().unwrap();
        let path = tmp.path().join("sprite.png");
        image::RgbaImage::from_pixel(8, 4, image::Rgba([255, 0, 0, 255]))
            .save(&path)
            .unwrap();

        let Some(Preview::Picture { image, size }) = picture(&path) else {
            panic!("a PNG reads as a picture");
        };
        assert_eq!(size, [8, 4]);
        assert_eq!(image.as_bytes(0).unwrap()[..4], [0, 0, 255, 255]);

        std::fs::write(&path, b"not a picture").unwrap();
        assert!(picture(&path).is_none());
    }
}
