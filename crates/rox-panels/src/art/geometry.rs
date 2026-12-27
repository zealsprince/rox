use super::*;

impl ArtPanel {
    pub(super) fn frame(&self) -> (f32, f32) {
        let w = f32::from(self.size.width);
        let h = f32::from(self.size.height);
        if w <= 0. || h <= 0. {
            (FALLBACK_W, FALLBACK_H)
        } else {
            (w, h)
        }
    }

    pub(super) fn hero_side(&self) -> f32 {
        let (w, h) = self.frame();
        let avail_h = h - LABEL_H;

        let (floor, sides) = if self.config.reflection {
            (1.0 + REFL, 1.0 + 2.0 * REFL)
        } else {
            (1.0, 1.0)
        };

        let cap = if self.config.fill {
            1.0
        } else {
            (0.42 * SHIFT0 / self.config.spacing.max(1.)).min(1.0)
        };
        match self.axis() {
            Axis::Horizontal => (avail_h * 0.9 / floor).min(w * cap),
            Axis::Vertical => (w * 0.86 / sides).min(avail_h * cap),
        }
        .max(48.)
    }

    pub(super) fn step_px(&self) -> f32 {
        (self.hero_side() * self.config.stride / 100.).max(1.)
    }

    pub(super) fn visible(&self) -> i64 {
        self.config.visible.max(1) as i64
    }

    fn receded(&self, ix: usize) -> bool {
        if self.hovered == Some(ix) || self.playing_ix == Some(ix) {
            return false;
        }
        self.config.dim_always || self.playing
    }

    pub(super) fn dim_target(&self, ix: usize) -> f32 {
        if self.config.dim_playing && self.receded(ix) {
            1.0 - self.config.dim / TILE_DIM_MAX
        } else {
            1.0
        }
    }

    pub(super) fn desaturated(&self, ix: usize) -> bool {
        self.config.desaturate_playing && self.receded(ix)
    }

    /// Aims the clip at the cover that's meant, and lets its next frame come while that cover
    /// shows. Call it from render only.
    pub(super) fn aim(&mut self, moving: bool, window: &Window, cx: &mut Context<Self>) {
        if moving {
            self.pointed = None;
        }

        // A disc turns the still.
        let plays = self.config.animated && self.config.disc_style == DiscStyle::Off;
        let front = self.goal.round().max(0.) as usize;
        let ix = plays
            .then(|| meant(moving, self.pointed, self.aimed, front))
            .flatten();
        let target = ix.and_then(|ix| self.art_id(ix, cx));

        self.aimed = target.and(ix);
        self.preview
            .update(cx, |preview, cx| preview.aim(target, cx));

        let Some(ix) = self.aimed else {
            return;
        };
        let away = (ix as f32 - self.pos).abs();
        if self.edge_fade(away) <= 0. {
            return;
        }
        let side = px(self.hero_side() * SHRINK.powf(away).max(MIN_SCALE));
        self.preview
            .update(cx, |preview, cx| preview.drew(side, window, cx));
    }

    /// What a cover is painted from: its clip's frame while that plays, else the still.
    pub(super) fn art_of(&self, ix: usize, thumb: Thumb, cx: &App) -> Option<ImageSource> {
        let frame = (self.aimed == Some(ix))
            .then(|| self.preview.read(cx).frame())
            .flatten();

        match (frame, thumb) {
            (Some(frame), _) => Some(frame.into()),
            (None, Thumb::Ready(image)) => Some(image.into()),
            _ => None,
        }
    }

    pub(super) fn disc_of(
        &mut self,
        path: PathBuf,
        image: Arc<gpui::Image>,
        cx: &mut Context<Self>,
    ) -> Option<Arc<RenderImage>> {
        if let Some(disc) = self.discs.ready(&path) {
            return Some(disc);
        }
        let shape = match self.config.disc_style {
            DiscStyle::Cd => DiscShape::Cd,
            DiscStyle::Vinyl => DiscShape::Vinyl,
            DiscStyle::Off => return None,
        };
        if !self.discs.begin(&path) {
            return None;
        }
        cx.spawn(async move |this, cx| {
            let baked = cx
                .background_executor()
                .spawn(async move {
                    discs::bake_disc(&image.bytes, shape)
                        .map(|disc| Arc::new(RenderImage::new(vec![Frame::new(disc)])))
                })
                .await;
            this.update(cx, |this, cx| {
                this.discs.finish(&path, baked);
                cx.notify();
            })
            .ok();
        })
        .detach();
        None
    }

    pub(super) fn quad_canvas(
        quad: [[f32; 2]; 4],
        image: Option<ImageSource>,
        bake: Option<Arc<RenderImage>>,
        grayscale: bool,
        fade: [f32; 4],
        wash: gpui::Hsla,
        flip: Option<Axis>,
    ) -> AnyElement {
        canvas(
            |_, _, _| (),
            move |bounds: Bounds<Pixels>, _, window, cx| {
                let full = Bounds {
                    origin: point(0., 0.),
                    size: size(1., 1.),
                };
                let data = match &bake {
                    Some(bake) => Some((bake.clone(), full)),
                    None => image.as_ref().and_then(|image| {
                        image
                            .use_data(None, window, cx)
                            .and_then(|result| result.ok())
                            .map(|data| {
                                let source = square_source(&data);
                                (data, source)
                            })
                    }),
                };
                let Some((data, mut source)) = data else {
                    return;
                };

                match flip {
                    Some(Axis::Horizontal) => {
                        source.origin.y += source.size.height;
                        source.size.height = -source.size.height;
                    }
                    Some(Axis::Vertical) => {
                        source.origin.x += source.size.width;
                        source.size.width = -source.size.width;
                    }
                    None => {}
                }
                let corners = quad
                    .map(|[x, y]| gpui::point(bounds.origin.x + px(x), bounds.origin.y + px(y)));
                let _ = window.paint_image_quad(corners, source, data, 0, grayscale, fade, wash);
            },
        )
        .absolute()
        .size_full()
        .into_any_element()
    }

    pub(super) fn warm_discs(&mut self, cx: &mut Context<Self>) {
        if self.config.disc_style == DiscStyle::Off {
            return;
        }
        let last = self.cells.len().saturating_sub(1) as i64;
        let reach = self.visible() + WARM;
        let center = self.pos.round() as i64;
        let lo = (center - reach).clamp(0, last);
        let hi = (center + reach).clamp(0, last);

        let mut window: Vec<i64> = (lo..=hi).collect();
        window.sort_by_key(|ix| (ix - center).abs());
        for ix in window {
            let ix = ix as usize;
            let Some(path) = self.art_path(ix, cx) else {
                continue;
            };
            let Thumb::Ready(image) = self
                .state
                .thumbs
                .update(cx, |thumbs, cx| thumbs.get(&path, cx))
            else {
                continue;
            };
            self.disc_of(path, image, cx);
        }
    }

    pub(super) fn set_disc_style(&mut self, style: DiscStyle, cx: &mut Context<Self>) {
        if self.config.disc_style != style {
            self.config.disc_style = style;
            self.discs.clear();
        }
        cx.notify();
    }

    pub(super) fn edge_fade(&self, a: f32) -> f32 {
        let depth = self.visible() as f32;
        ((depth + EDGE_FADE - a) / EDGE_FADE).clamp(0., 1.)
    }

    fn recede(&self, a: f32) -> f32 {
        let depth = self.visible() as f32;
        let back = (self.config.recede / 100.).clamp(0., 1.);
        1.0 - (1.0 - (1.0 - back) * (a / depth)).clamp(back, 1.0)
    }

    pub(super) fn outline(&self, d: f32, hero: f32, cx_px: f32, cy_px: f32) -> [[f32; 2]; 4] {
        if self.config.perspective {
            return self.quad(d, hero, cx_px, cy_px);
        }
        let p = self.placement(d, hero, cx_px, cy_px);
        [
            [p.left, p.top],
            [p.left + p.w, p.top],
            [p.left + p.w, p.top + p.h],
            [p.left, p.top + p.h],
        ]
    }

    pub(super) fn hit(&self, at: gpui::Point<Pixels>) -> Option<usize> {
        let p = [
            f32::from(at.x - self.origin.x),
            f32::from(at.y - self.origin.y),
        ];
        self.hits
            .iter()
            .find(|(_, quad)| inside(quad, p))
            .map(|(ix, _)| *ix)
    }

    pub(super) fn placement(&self, d: f32, hero: f32, cx_px: f32, cy_px: f32) -> Placement {
        let a = d.abs();
        let scale = SHRINK.powf(a).max(MIN_SCALE);

        let turn = if self.config.perspective {
            a.clamp(0., 1.)
        } else {
            0.
        };
        let side = hero * scale;
        let off = self.offset_units(d) * hero;
        let (cover_x, cover_y, w, h) = match self.axis() {
            Axis::Horizontal => (cx_px + off, cy_px, side, side),
            Axis::Vertical => (cx_px, cy_px + off, side, side),
        };
        Placement {
            left: cover_x - w / 2.0,
            top: cover_y - h / 2.0,
            w,
            h,
            fade: self.edge_fade(a),
            recede: self.recede(a),
            turn,
        }
    }

    pub(super) fn quad(&self, d: f32, hero: f32, cx_px: f32, cy_px: f32) -> [[f32; 2]; 4] {
        let a = d.abs();
        let scale = SHRINK.powf(a).max(MIN_SCALE);
        let half = hero * scale / 2.0;
        let theta = self.config.tilt.to_radians() * a.clamp(0., 1.) * d.signum();
        let (sin, cos) = theta.sin_cos();
        let focal = hero * FOCAL;
        let off = self.offset_units(d) * hero;

        let edge = |u: f32| {
            let s = focal / (focal + u * sin);

            let s = s.min(hero / 2.0 / half);
            (u * cos * s, half * s)
        };
        let (near, near_half) = edge(-half);
        let (far, far_half) = edge(half);
        match self.axis() {
            Axis::Horizontal => {
                let cx0 = cx_px + off;
                [
                    [cx0 + near, cy_px - near_half],
                    [cx0 + far, cy_px - far_half],
                    [cx0 + far, cy_px + far_half],
                    [cx0 + near, cy_px + near_half],
                ]
            }
            Axis::Vertical => {
                let cy0 = cy_px + off;
                [
                    [cx_px - near_half, cy0 + near],
                    [cx_px + near_half, cy0 + near],
                    [cx_px + far_half, cy0 + far],
                    [cx_px - far_half, cy0 + far],
                ]
            }
        }
    }

    fn offset_units(&self, d: f32) -> f32 {
        let s = d.signum();
        let a = d.abs();
        let shift = self.config.spacing / 100.;
        if a <= 1.0 {
            s * shift * a
        } else {
            s * (shift + self.config.stride / 100. * (a - 1.0))
        }
    }
}
