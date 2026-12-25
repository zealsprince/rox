//! gpui has no runtime blur (`blur_radius` is shadow-only), so a small image
//! is baked off the UI thread and the upscale does the rest.

use std::path::PathBuf;
use std::sync::Arc;
use std::time::Instant;

use gpui::{
    AnyElement, App, Context, Entity, Image, ImageFormat, ObjectFit, Pixels, RenderImage, Rgba,
    Subscription, Window, div, img, prelude::*,
};
use image::{Frame, RgbaImage};
use std::sync::RwLock;

use rox_design::{cover, palette, tokens};
use rox_library::cue::TrackKey;
use rox_playback::IcyTitle;

use crate::catalog::{Library, LibraryEvent};
use crate::player::Player;
use crate::radio::{Radio, TitleChanged};
use crate::radio_art::{self, StationArt};
use crate::thumbs::Thumbs;

type ShadeFn = dyn Fn(&mut Window, &mut App) -> Option<AnyElement> + Send + Sync;

static SHADE: RwLock<Option<Arc<ShadeFn>>> = RwLock::new(None);

pub fn set_shade(
    shade: impl Fn(&mut Window, &mut App) -> Option<AnyElement> + Send + Sync + 'static,
) {
    *SHADE.write().unwrap() = Some(Arc::new(shade));
}

type GateFn = dyn Fn(&Window, &App) -> bool + Send + Sync;

static GATE: RwLock<Option<Arc<GateFn>>> = RwLock::new(None);

pub fn set_gate(gate: impl Fn(&Window, &App) -> bool + Send + Sync + 'static) {
    *GATE.write().unwrap() = Some(Arc::new(gate));
}

const BAKE_SIZE: u32 = 128;

const RETIRE_AFTER: std::time::Duration = std::time::Duration::from_secs(2);

const BLUR_SIGMA: f32 = 8.0;

#[derive(Clone, PartialEq)]
enum Playing {
    File(PathBuf),
    Row(String),
}

impl Playing {
    fn of(key: &TrackKey) -> Self {
        if key.is_local() {
            Playing::File(key.path.clone())
        } else {
            Playing::Row(key.path.to_string_lossy().into_owned())
        }
    }
}

pub struct NowPlayingArt {
    player: Entity<Player>,
    thumbs: Entity<Thumbs>,
    current: Option<Playing>,
    station: StationArt,
    backdrop: Option<Arc<RenderImage>>,
    live: Option<Arc<Image>>,
    /// A surface may still paint the old handle, and dropping a texture under a
    /// paint panics in the atlas.
    retiring: Vec<(Arc<Image>, Instant)>,
    generation: u64,
    bake_gen: u64,
    shown: Option<u64>,
    has_art: bool,
    _player_changed: Subscription,
    _title_changed: Subscription,
    _library_changed: Subscription,
}

impl NowPlayingArt {
    pub fn new(
        player: Entity<Player>,
        radio: &Entity<Radio>,
        thumbs: &Entity<Thumbs>,
        library: &Entity<Library>,
        cx: &mut Context<Self>,
    ) -> Self {
        let _player_changed =
            crate::player::observe_clock(&player, cx, |this: &mut Self, _, cx| this.sync(cx));
        let _title_changed = cx.subscribe(radio, |this: &mut Self, _, event: &TitleChanged, cx| {
            this.on_title(&event.title, cx);
        });

        let _library_changed =
            cx.subscribe(library, |this: &mut Self, _, event: &LibraryEvent, cx| {
                if matches!(event, LibraryEvent::Updated)
                    && let Some(Playing::File(path)) = this.current.clone()
                {
                    this.read_file(path, cx);
                }
            });

        NowPlayingArt {
            player,
            thumbs: thumbs.clone(),
            current: None,
            station: StationArt::default(),
            backdrop: None,
            live: None,
            retiring: Vec::new(),
            generation: 0,
            bake_gen: 0,
            shown: None,
            has_art: false,
            _player_changed,
            _title_changed,
            _library_changed,
        }
    }

    pub fn backdrop(&self) -> Option<Arc<RenderImage>> {
        self.backdrop.clone()
    }

    pub fn live_art(&self) -> Option<Arc<Image>> {
        self.live.clone()
    }

    pub fn has_art(&self) -> bool {
        self.has_art
    }

    fn sync(&mut self, cx: &mut Context<Self>) {
        self.retire_due(cx);

        let (playing, between_tracks) = {
            let player = self.player.read(cx);
            let now = player.now_playing();

            let playing = now.as_ref().map(|now| Playing::of(&now.key));

            let between_tracks = now.is_none() && player.is_active() && !player.queue_ended();
            (playing, between_tracks)
        };

        if between_tracks {
            return;
        }
        if playing == self.current {
            return;
        }

        self.current = playing.clone();
        self.generation += 1;
        let generation = self.generation;
        self.station.clear();

        match playing {
            Some(Playing::File(path)) => self.read_file(path, cx),

            Some(Playing::Row(key)) => {
                let Some(conn) = self.thumbs.read(cx).store_conn() else {
                    self.show(None, cx);
                    return;
                };

                cx.spawn(async move |this, cx| {
                    let bytes = cx
                        .background_executor()
                        .spawn(async move { crate::sources::art(&conn, &key) })
                        .await;
                    this.update(cx, |this, cx| {
                        if this.generation != generation {
                            return;
                        }
                        this.station.set_station(bytes);
                        this.show_station(cx);
                    })
                    .ok();
                })
                .detach();
            }

            None => self.show(None, cx),
        }
    }

    fn read_file(&mut self, path: PathBuf, cx: &mut Context<Self>) {
        let generation = self.generation;
        cx.spawn(async move |this, cx| {
            let bytes = cx
                .background_executor()
                .spawn(
                    async move { rox_library::art::cover_art(&path).map(|(bytes, _mime)| bytes) },
                )
                .await;
            this.update(cx, |this, cx| {
                if this.generation != generation {
                    return;
                }
                this.show(bytes, cx);
            })
            .ok();
        })
        .detach();
    }

    fn on_title(&mut self, title: &IcyTitle, cx: &mut Context<Self>) {
        if !matches!(self.current, Some(Playing::Row(_))) {
            return;
        }

        let generation = self.station.arm();
        let Some(query) = radio_art::query(title) else {
            if self.station.land(generation, None) {
                self.show_station(cx);
            }
            return;
        };

        cx.spawn(async move |this, cx| {
            let bytes = cx
                .background_executor()
                .spawn(async move { radio_art::lookup(&query) })
                .await;
            this.update(cx, |this, cx| {
                if this.station.land(generation, bytes) {
                    this.show_station(cx);
                }
            })
            .ok();
        })
        .detach();
    }

    fn retire_due(&mut self, cx: &mut Context<Self>) {
        let now = Instant::now();
        let mut due = Vec::new();
        self.retiring.retain(|(image, since)| {
            if now.duration_since(*since) < RETIRE_AFTER {
                return true;
            }
            due.push(Arc::clone(image));
            false
        });

        for image in due {
            image.remove_asset(cx);
        }
    }

    fn show_station(&mut self, cx: &mut Context<Self>) {
        let bytes = self.station.current().map(<[u8]>::to_vec);
        self.show(bytes, cx);
    }

    fn show(&mut self, bytes: Option<Vec<u8>>, cx: &mut Context<Self>) {
        if self.has_art != bytes.is_some() {
            self.has_art = bytes.is_some();
            cx.notify();
        }

        let shown = bytes.as_deref().map(rox_library::hash::fnv1a);
        if shown == self.shown {
            return;
        }
        self.shown = shown;

        // Retire the replaced handle, since gpui's asset cache never evicts.
        let live = bytes
            .as_ref()
            .filter(|_| matches!(self.current, Some(Playing::Row(_))))
            .map(|bytes| Arc::new(Image::from_bytes(image_format(bytes), bytes.clone())));
        if let Some(old) = std::mem::replace(&mut self.live, live)
            && self.live.as_ref().is_none_or(|new| new.id() != old.id())
        {
            self.retiring.push((old, Instant::now()));
        }

        self.bake_gen += 1;
        let bake_gen = self.bake_gen;

        let Some(bytes) = bytes else {
            if self.backdrop.take().is_some() {
                cx.notify();
            }

            palette::set_seed(self.player.entity_id(), None, cx);
            return;
        };

        cx.spawn(async move |this, cx| {
            let baked = cx
                .background_executor()
                .spawn(async move { bake(&bytes) })
                .await;
            this.update(cx, |this, cx| {
                if this.bake_gen != bake_gen {
                    return;
                }
                let (backdrop, seed) = match baked {
                    Some((image, seed)) => (Some(image), Some(seed)),
                    None => (None, None),
                };
                this.backdrop = backdrop;
                palette::set_seed(this.player.entity_id(), seed, cx);
                cx.notify();
            })
            .ok();
        })
        .detach();
    }
}

/// gpui decodes by the format it's told rather than by sniffing, and
/// providers mix PNG and JPEG.
fn image_format(bytes: &[u8]) -> ImageFormat {
    match image::guess_format(bytes) {
        Ok(image::ImageFormat::Png) => ImageFormat::Png,
        Ok(image::ImageFormat::WebP) => ImageFormat::Webp,
        Ok(image::ImageFormat::Gif) => ImageFormat::Gif,
        Ok(image::ImageFormat::Bmp) => ImageFormat::Bmp,
        Ok(image::ImageFormat::Tiff) => ImageFormat::Tiff,
        _ => ImageFormat::Jpeg,
    }
}

fn bake(bytes: &[u8]) -> Option<(Arc<RenderImage>, palette::Seed)> {
    let art = image::load_from_memory(bytes).ok()?;
    let small = art.thumbnail(BAKE_SIZE, BAKE_SIZE).into_rgba8();
    let seed = extract_seed(&small);
    let mut baked = image::imageops::blur(&small, BLUR_SIGMA);
    // The renderer needs BGRA, the same swizzle gpui's own decode does.
    for pixel in baked.as_chunks_mut::<4>().0 {
        pixel.swap(0, 2);
    }
    Some((Arc::new(RenderImage::new(vec![Frame::new(baked)])), seed))
}

const SEED_BANDS: usize = 24;
const SEED_MIN_CHROMA: f32 = 0.03;

const SEED_MIN_SEPARATION: usize = 4;

fn extract_seed(small: &RgbaImage) -> palette::Seed {
    let mut weight = [0.0f32; SEED_BANDS];
    let mut lightness = [0.0f32; SEED_BANDS];
    let mut chroma = [0.0f32; SEED_BANDS];
    let mut sin = [0.0f32; SEED_BANDS];
    let mut cos = [0.0f32; SEED_BANDS];
    let mut cover_l = 0.0f32;
    for pixel in small.pixels() {
        let color = Rgba {
            r: pixel[0] as f32 / 255.0,
            g: pixel[1] as f32 / 255.0,
            b: pixel[2] as f32 / 255.0,
            a: 1.0,
        };
        let (l, c, h) = palette::rgba_to_oklch(color);
        cover_l += l;
        if c < SEED_MIN_CHROMA || !(0.15..=0.95).contains(&l) {
            continue;
        }
        let band = (((h / std::f32::consts::TAU) + 0.5) * SEED_BANDS as f32) as usize;
        let band = band.min(SEED_BANDS - 1);
        weight[band] += c;
        lightness[band] += l * c;
        chroma[band] += c * c;
        sin[band] += h.sin() * c;
        cos[band] += h.cos() * c;
    }
    let pixels = (small.width() * small.height()).max(1) as f32;

    let floor = pixels * 0.02 * SEED_MIN_CHROMA;

    let pooled = |values: &[f32; SEED_BANDS], band: usize| {
        values[(band + SEED_BANDS - 1) % SEED_BANDS]
            + values[band]
            + values[(band + 1) % SEED_BANDS]
    };
    let votes: [f32; SEED_BANDS] = std::array::from_fn(|band| pooled(&weight, band));
    let window_color = |band: usize| {
        palette::oklch_to_rgba(
            pooled(&lightness, band) / votes[band],
            pooled(&chroma, band) / votes[band],
            pooled(&sin, band).atan2(pooled(&cos, band)),
            1.0,
        )
    };

    let best = (0..SEED_BANDS)
        .filter(|&band| votes[band] >= floor)
        .max_by(|a, b| votes[*a].total_cmp(&votes[*b]));
    let second = best.and_then(|best| {
        (0..SEED_BANDS)
            .filter(|&band| {
                let apart = band.abs_diff(best);
                apart.min(SEED_BANDS - apart) >= SEED_MIN_SEPARATION
            })
            .filter(|&band| votes[band] >= floor)
            .max_by(|a, b| votes[*a].total_cmp(&votes[*b]))
    });
    palette::Seed {
        primary: best.map(window_color),
        secondary: second.map(window_color),
        lightness: cover_l / pixels,
        parts: cover::parts(small.as_raw()),
    }
}

pub struct WindowBackdrop {
    from: Option<Arc<RenderImage>>,
    to: Option<Arc<RenderImage>>,
    fade_at: Instant,
}

impl Default for WindowBackdrop {
    fn default() -> Self {
        WindowBackdrop {
            from: None,
            to: None,
            fade_at: Instant::now() - std::time::Duration::from_secs_f32(tokens::EASE_SECS),
        }
    }
}

/// gpui's atlas sampler blends a sprite's outer half texel with its packed
/// neighbour. Two texels of overscan push that outside the clip.
const OVERSCAN_TEXELS: f32 = 2.0;

fn sheet(image: &Arc<RenderImage>, opacity: f32, overscan: Pixels) -> AnyElement {
    div()
        .absolute()
        .inset(-overscan)
        .opacity(opacity)
        .child(img(image.clone()).size_full().object_fit(ObjectFit::Cover))
        .into_any_element()
}

/// The leaving and the arriving sheet's opacity, `u` of the way through a fade. Together they
/// cover what's behind them by `strength` throughout, or the desktop flashes through mid-fade.
fn sheet_opacities(u: f32, strength: f32, arriving: bool) -> (f32, f32) {
    let to = u * strength;
    let from = (1.0 - u) * strength;
    if !arriving || to >= 1.0 {
        return (from, to);
    }

    (from / (1.0 - to), to)
}

fn overscan(window: &Window) -> Pixels {
    let viewport = window.viewport_size();
    viewport.width.max(viewport.height) / BAKE_SIZE as f32 * OVERSCAN_TEXELS
}

impl WindowBackdrop {
    fn retarget(&mut self, image: Option<Arc<RenderImage>>, window: &mut Window) {
        if self.to.as_ref().map(|i| i.id) == image.as_ref().map(|i| i.id) {
            return;
        }
        let abandoned =
            if rox_core::settings::motion_progress(self.fade_at, tokens::EASE_SECS) >= 1.0 {
                std::mem::replace(&mut self.from, self.to.take())
            } else {
                self.to.take()
            };
        if let Some(old) = abandoned {
            let _ = window.drop_image(old);
        }
        self.to = image;
        self.fade_at = Instant::now();
    }

    pub fn layer(
        &mut self,
        art: &Entity<NowPlayingArt>,
        window: &mut Window,
        cx: &mut App,
    ) -> Option<AnyElement> {
        let allowed = GATE
            .read()
            .unwrap()
            .clone()
            .is_none_or(|gate| gate(window, cx));
        let image = if allowed && palette::art_theming() {
            art.read(cx).backdrop()
        } else {
            None
        };
        self.retarget(image, window);
        let u = rox_core::settings::motion_progress(self.fade_at, tokens::EASE_SECS);
        if u < 1.0 {
            window.request_animation_frame();
        } else {
            if let Some(old) = self.from.take() {
                let _ = window.drop_image(old);
            }
        }

        let shade = SHADE
            .read()
            .unwrap()
            .clone()
            .and_then(|shade| shade(window, cx));
        let baked = self.from.is_some() || self.to.is_some();
        if !baked && shade.is_none() {
            return Some(
                div()
                    .absolute()
                    .inset_0()
                    .bg(palette::backdrop_floor())
                    .into_any_element(),
            );
        }
        let u = u * u * (3.0 - 2.0 * u);

        let mut root = div().absolute().inset_0().overflow_hidden();
        let overscan = overscan(window);
        let desktop = palette::shows_desktop();
        // A shade can be see-through, and so is art that's still fading in.
        if !desktop {
            root = root.child(div().absolute().inset_0().bg(palette::backdrop_floor()));
        }

        // Over the desktop the wash would be a floor of its own, so the art thins instead.
        let strength = if desktop {
            1.0 - palette::backdrop_wash().a
        } else {
            1.0
        };
        let (from, to) = sheet_opacities(u, strength, self.to.is_some());
        if let Some(image) = &self.from {
            root = root.child(sheet(image, from, overscan));
        }
        if let Some(image) = &self.to {
            root = root.child(sheet(image, to, overscan));
        }
        if baked && !desktop {
            root = root.child(div().absolute().inset_0().bg(palette::backdrop_wash()));
        }
        Some(root.children(shade).into_any_element())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use gpui::rgb;

    #[test]
    fn a_fade_between_covers_never_lets_more_desktop_through() {
        for strength in [0.3, 0.8, 1.0] {
            for step in 0..=10 {
                let u = step as f32 / 10.0;
                let (from, to) = sheet_opacities(u, strength, true);
                let covered = 1.0 - (1.0 - from) * (1.0 - to);
                assert!((covered - strength).abs() < 1e-5, "{strength} at {u}");
            }
        }

        assert_eq!(sheet_opacities(0.25, 0.8, false).0, 0.75 * 0.8);
    }

    fn hue_of(color: Rgba) -> f32 {
        palette::rgba_to_oklch(color).2
    }

    fn hue_dist(a: f32, b: f32) -> f32 {
        let d = (a - b).rem_euclid(std::f32::consts::TAU);
        d.min(std::f32::consts::TAU - d)
    }

    #[test]
    fn bright_cover_seeds_both_accents() {
        let small = RgbaImage::from_fn(100, 100, |x, _| {
            image::Rgba(match x {
                0..20 => [255, 0, 0, 255],
                20..30 => [0, 0, 255, 255],
                _ => [255, 255, 255, 255],
            })
        });
        let seed = extract_seed(&small);
        assert!(seed.lightness > 0.7, "read dark: {}", seed.lightness);
        let primary = seed.primary.expect("red should win the vote");
        let secondary = seed.secondary.expect("blue should place");
        assert!(hue_dist(hue_of(primary), hue_of(rgb(0xff0000))) < 0.3);
        assert!(hue_dist(hue_of(secondary), hue_of(rgb(0x0000ff))) < 0.3);
    }

    #[test]
    fn a_color_split_over_a_band_edge_still_wins() {
        use std::f32::consts::TAU;
        let centre = |band: usize| ((band as f32 + 0.5) / SEED_BANDS as f32 - 0.5) * TAU;
        let texel = |hue: f32| {
            let c = palette::oklch_to_rgba(0.7, 0.04, hue, 1.0);
            let byte = |v: f32| (v * 255.0).round() as u8;
            image::Rgba([byte(c.r), byte(c.g), byte(c.b), 255])
        };
        let (low, high) = (texel(centre(9)), texel(centre(10)));

        let small = RgbaImage::from_fn(100, 100, |x, y| match (x, y) {
            (0..10, 0..10) => low,
            (10..20, 0..10) => high,
            _ => image::Rgba([255, 255, 255, 255]),
        });
        let seed = extract_seed(&small);

        let primary = seed.primary.expect("the split color should win");
        let edge = (10.0 / SEED_BANDS as f32 - 0.5) * TAU;
        assert!(hue_dist(hue_of(primary), edge) < 0.15);
        assert!(seed.secondary.is_none(), "one color read as two");
    }

    #[test]
    fn dark_cover_seeds_its_one_color() {
        let small = RgbaImage::from_fn(100, 100, |x, _| {
            image::Rgba(if x < 10 {
                [0, 255, 0, 255]
            } else {
                [20, 20, 20, 255]
            })
        });
        let seed = extract_seed(&small);
        assert!(seed.lightness < 0.5, "read bright: {}", seed.lightness);
        let primary = seed.primary.expect("green should win the vote");
        assert!(hue_dist(hue_of(primary), hue_of(rgb(0x00ff00))) < 0.3);
        assert!(seed.secondary.is_none(), "found a second color in noise");
    }
}
