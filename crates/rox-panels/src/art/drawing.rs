use super::*;

impl ArtPanel {
    fn placeholder() -> AnyElement {
        div()
            .size_full()
            .flex()
            .items_center()
            .justify_center()
            .child(
                svg()
                    .path(icons::MUSIC)
                    .size(px(24.))
                    .text_color(palette::text_faint()),
            )
            .into_any_element()
    }

    pub(super) fn cover(
        &mut self,
        ix: usize,
        d: f32,
        hero: f32,
        cx_px: f32,
        cy_px: f32,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let dim = match self.cells.get(ix).and_then(|cell| cell.dim) {
            Some(dim) => dim,
            None => {
                let target = self.dim_target(ix);
                if let Some(cell) = self.cells.get_mut(ix) {
                    cell.dim = Some(target);
                }
                target
            }
        };
        let Placement {
            left: flat_left,
            top: flat_top,
            w: flat_w,
            h: flat_h,
            fade,
            recede,
            turn,
        } = self.placement(d, hero, cx_px, cy_px);
        let opacity = fade * dim;

        let scrim = 1.0 - (1.0 - turn * TURN_SCRIM) * (1.0 - recede);
        let wash = palette::alpha(palette::bg_root(), (scrim * 255.) as u8);
        let disc_on = self.config.disc_style != DiscStyle::Off;
        let persp = self.config.perspective;

        let quad = persp.then(|| self.quad(d, hero, cx_px, cy_px));
        let (left, top, w, h) = match &quad {
            Some(quad) => quad_aabb(quad),
            None => (flat_left, flat_top, flat_w, flat_h),
        };

        let radius = if persp {
            px(0.)
        } else if disc_on {
            px(w.min(h) / 2.)
        } else {
            px(w.min(h) * (self.config.rounding / 200.))
        };
        let is_hero = d.abs() < 0.5;

        let path = self.art_path(ix, cx);
        let thumb = match &path {
            Some(path) => self
                .state
                .thumbs
                .update(cx, |thumbs, cx| thumbs.get(path, cx)),
            None => Thumb::Missing,
        };

        let baked = if disc_on {
            match (&thumb, &path) {
                (Thumb::Ready(image), Some(path)) => self.disc_of(path.clone(), image.clone(), cx),
                _ => None,
            }
            .or_else(|| discs::blank_disc(self.config.disc_style))
        } else {
            None
        };
        let fit = ObjectFit::Cover;
        let desaturated = self.desaturated(ix);
        let disc_shown = baked.is_some();

        let has_content = disc_shown || matches!(thumb, Thumb::Ready(_));
        let quad_painted = quad.is_some() && has_content;
        let content: AnyElement = match (quad, thumb, baked) {
            (Some(quad), _, Some(bake)) => {
                let rel = quad.map(|[x, y]| [x - left, y - top]);
                Self::quad_canvas(
                    rel,
                    None,
                    Some(bake),
                    desaturated,
                    [1.; 4],
                    wash.into(),
                    None,
                )
            }
            (Some(quad), Thumb::Ready(image), None) => {
                let rel = quad.map(|[x, y]| [x - left, y - top]);
                Self::quad_canvas(
                    rel,
                    Some(image),
                    None,
                    desaturated,
                    [1.; 4],
                    wash.into(),
                    None,
                )
            }

            (None, _, Some(disc)) => img(disc)
                .size_full()
                .object_fit(ObjectFit::Fill)
                .grayscale(desaturated)
                .into_any_element(),
            (None, Thumb::Ready(image), None) => img(image)
                .size_full()
                .overflow_hidden()
                .object_fit(fit)
                .grayscale(desaturated)
                .rounded(radius)
                .into_any_element(),
            _ => Self::placeholder(),
        };
        div()
            .id(ix)
            .absolute()
            .left(px(left))
            .top(px(top))
            .w(px(w))
            .h(px(h))
            .overflow_hidden()
            .rounded(radius)
            .when(!disc_shown && !quad_painted, |el| {
                el.bg(palette::bg_elevated())
            })
            .opacity(opacity)
            .when(self.config.shadow, |el| {
                el.shadow(vec![BoxShadow {
                    color: hsla(0., 0., 0., 0.35),
                    offset: point(px(0.), px(h * 0.05)),
                    blur_radius: px(h * 0.10),
                    spread_radius: px(0.),
                }])
            })
            // gpui hands a turned cover's whole box the pointer, so the shelf tests outlines instead.
            .cursor_pointer()
            .child(content)
            .when(!quad_painted && has_content && scrim > 0.008, |d| {
                d.child(div().absolute().inset_0().rounded(radius).bg(wash))
            })
            .when(is_hero && self.selected.contains(&ix), |d| {
                d.child(
                    div()
                        .absolute()
                        .inset_0()
                        .border_2()
                        .rounded(radius)
                        .border_color(palette::accent()),
                )
            })
            .into_any_element()
    }

    pub(super) fn reflection(
        &mut self,
        ix: usize,
        d: f32,
        hero: f32,
        cx_px: f32,
        cy_px: f32,
        cx: &mut Context<Self>,
    ) -> Option<AnyElement> {
        let path = self.art_path(ix, cx)?;
        let thumb = self
            .state
            .thumbs
            .update(cx, |thumbs, cx| thumbs.get(&path, cx));
        let image = match thumb {
            Thumb::Ready(image) => Some(image),
            _ => None,
        };
        let Placement {
            left,
            top,
            w,
            h,
            fade,
            recede,
            turn: _,
        } = self.placement(d, hero, cx_px, cy_px);

        let wash = palette::alpha(palette::bg_root(), (recede * 255.) as u8).into();

        let dim = self
            .cells
            .get(ix)
            .and_then(|cell| cell.dim)
            .unwrap_or_else(|| self.dim_target(ix));

        let disc_on = self.config.disc_style != DiscStyle::Off;
        let baked = if disc_on {
            self.discs
                .ready(&path)
                .or_else(|| discs::blank_disc(self.config.disc_style))
        } else {
            None
        };
        if baked.is_none() && image.is_none() {
            return None;
        }
        let quad = if self.config.perspective {
            self.quad(d, hero, cx_px, cy_px)
        } else {
            [
                [left, top],
                [left + w, top],
                [left + w, top + h],
                [left, top + h],
            ]
        };

        let spent = 1.0 - 1.0 / REFL;
        let desaturated = self.desaturated(ix);

        let axis = self.axis();
        let (clip_lo, clip_hi) = if d.abs() > 0.5 {
            let occluder = self.quad(d - d.signum(), hero, cx_px, cy_px);
            let (ol, ot, ow, oh) = quad_aabb(&occluder);
            match axis {
                Axis::Horizontal if d > 0. => (ol + ow, f32::INFINITY),
                Axis::Horizontal => (f32::NEG_INFINITY, ol),
                Axis::Vertical if d > 0. => (ot + oh, f32::INFINITY),
                Axis::Vertical => (f32::NEG_INFINITY, ot),
            }
        } else {
            (f32::NEG_INFINITY, f32::INFINITY)
        };

        let mirror_el = |mirror: [[f32; 2]; 4], fade_corners: [f32; 4]| {
            let (rl, rt, rw, rh) = quad_aabb(&mirror);
            let (mut cl, mut ct, mut cw, mut ch) = (rl, rt, rw, rh);
            match axis {
                Axis::Horizontal => {
                    let left = rl.max(clip_lo);
                    let right = (rl + rw).min(clip_hi);
                    cl = left;
                    cw = right - left;
                }
                Axis::Vertical => {
                    let top = rt.max(clip_lo);
                    let bottom = (rt + rh).min(clip_hi);
                    ct = top;
                    ch = bottom - top;
                }
            }
            if cw <= 0. || ch <= 0. {
                return None;
            }
            let rel = mirror.map(|[x, y]| [x - cl, y - ct]);
            Some(
                div()
                    .absolute()
                    .left(px(cl))
                    .top(px(ct))
                    .w(px(cw))
                    .h(px(ch))
                    .overflow_hidden()
                    .child(Self::quad_canvas(
                        rel,
                        image.clone(),
                        baked.clone(),
                        desaturated,
                        fade_corners,
                        wash,
                        Some(axis),
                    )),
            )
        };
        let element = match axis {
            Axis::Horizontal => mirror_el(
                [
                    [quad[3][0], quad[3][1] + REFL_GAP],
                    [quad[2][0], quad[2][1] + REFL_GAP],
                    [quad[2][0], 2. * quad[2][1] - quad[1][1] + REFL_GAP],
                    [quad[3][0], 2. * quad[3][1] - quad[0][1] + REFL_GAP],
                ],
                [1., 1., spent, spent],
            )
            .map(|el| el.into_any_element()),
            Axis::Vertical => {
                let left = mirror_el(
                    [
                        [2. * quad[0][0] - quad[1][0] - REFL_GAP, quad[0][1]],
                        [quad[0][0] - REFL_GAP, quad[0][1]],
                        [quad[3][0] - REFL_GAP, quad[3][1]],
                        [2. * quad[3][0] - quad[2][0] - REFL_GAP, quad[3][1]],
                    ],
                    [spent, 1., 1., spent],
                );
                let right = mirror_el(
                    [
                        [quad[1][0] + REFL_GAP, quad[1][1]],
                        [2. * quad[1][0] - quad[0][0] + REFL_GAP, quad[1][1]],
                        [2. * quad[2][0] - quad[3][0] + REFL_GAP, quad[2][1]],
                        [quad[2][0] + REFL_GAP, quad[2][1]],
                    ],
                    [1., spent, spent, 1.],
                );
                if left.is_none() && right.is_none() {
                    None
                } else {
                    Some(
                        div()
                            .absolute()
                            .inset_0()
                            .when_some(left, |el, mirror| el.child(mirror))
                            .when_some(right, |el, mirror| el.child(mirror))
                            .into_any_element(),
                    )
                }
            }
        };
        let element = element?;
        Some(
            div()
                .absolute()
                .inset_0()
                .opacity(fade * dim * REFL_OP)
                .child(element)
                .into_any_element(),
        )
    }

    pub(super) fn glow(&self, hero: f32, cx_px: f32, cy_px: f32) -> AnyElement {
        let side = hero * 0.9;
        div()
            .absolute()
            .left(px(cx_px - side / 2.))
            .top(px(cy_px - side / 2.))
            .w(px(side))
            .h(px(side))
            .rounded_full()
            .shadow(vec![BoxShadow {
                color: palette::alpha(palette::accent(), 0x40).into(),
                offset: point(px(0.), px(0.)),
                blur_radius: px(hero * 0.45),
                spread_radius: px(hero * 0.08),
            }])
            .into_any_element()
    }

    pub(super) fn label(&self, ix: usize, pos: LabelPos, below: f32, rail: bool, cx: &App) -> Div {
        let (album, album_reading, artist, artist_reading) = {
            let library = self.state.library.read(cx);
            match (self.cells.get(ix), library.projection()) {
                (Some(cell), Some(projection)) => self
                    .view
                    .get(cell.start)
                    .map(|&row| {
                        let v = projection.resolve(row);

                        let (artist, artist_sort) = if v.album_artist.is_empty() {
                            (v.artist, v.artist_sort)
                        } else {
                            (v.album_artist, v.album_artist_sort)
                        };
                        (
                            SharedString::from(v.album.to_string()),
                            SharedString::from(v.album_sort.to_string()),
                            SharedString::from(artist.to_string()),
                            SharedString::from(artist_sort.to_string()),
                        )
                    })
                    .unwrap_or_default(),
                _ => Default::default(),
            }
        };
        let readings = crate::settings::show_readings();
        let has_text = !album.is_empty() || !artist.is_empty();
        let anchor = div().absolute().left_0().right_0();
        let anchor = match pos {
            LabelPos::Top => anchor.top(px(if rail { 22. } else { 6. })),
            LabelPos::Center => anchor.top(px(below)),
            LabelPos::Bottom | LabelPos::Hidden => anchor.bottom(px(if rail { 22. } else { 6. })),
        };
        anchor.flex().flex_col().items_center().when(has_text, |d| {
            d.child(
                div()
                    .max_w(relative(0.9))
                    .px(tokens::SPACE_SM)
                    .py(tokens::SPACE_XS)
                    .rounded(tokens::RADIUS)
                    .bg(palette::alpha(palette::bg_root(), 0xB0))
                    .flex()
                    .flex_col()
                    .items_center()
                    .when(!album.is_empty(), |d| {
                        d.child(
                            div()
                                .max_w(relative(1.0))
                                .truncate()
                                .text_color(palette::text_bright())
                                .child(panel::named(&album, &album_reading, readings)),
                        )
                    })
                    .when(!artist.is_empty(), |d| {
                        d.child(
                            div()
                                .max_w(relative(1.0))
                                .truncate()
                                .text_xs()
                                .text_color(palette::text_secondary())
                                .child(panel::named(&artist, &artist_reading, readings)),
                        )
                    }),
            )
        })
    }

    pub(super) fn toolbar(&self, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        div()
            .flex_none()
            .h(px(36.))
            .px(tokens::SPACE_SM)
            .flex()
            .flex_row()
            .items_center()
            .bg(palette::bg_toolbar())
            .border_b_1()
            .border_color(palette::border())
            .child(
                self.search
                    .update(cx, |search, cx| search.element(cx))
                    .flex_1(),
            )
    }

    pub(super) fn letter_rail(&self, axis: Axis, cx: &mut Context<Self>) -> Option<Div> {
        if !self.config.letters {
            return None;
        }
        let center = self.pos.round().max(0.) as usize;
        let active = self
            .letters
            .iter()
            .rposition(|&(_, ix)| ix <= center)
            .unwrap_or(0);
        let start = self.config.letters_side == LetterSide::Start;
        let rail = panel::letter_rail(
            &self.letters,
            active,
            axis == Axis::Horizontal,
            self.config.letters_compact,
            |this: &mut Self, first, cx| {
                this.touch_resume(cx);
                this.navigate(first, cx);
            },
            cx,
        )?;
        Some(if axis == Axis::Horizontal {
            let rail = div().absolute().left_0().right_0().child(rail);
            if start {
                rail.top(tokens::SPACE_XS)
            } else {
                rail.bottom(tokens::SPACE_XS)
            }
        } else {
            let rail = div().absolute().top_0().bottom_0().child(rail);
            if start {
                rail.left(tokens::SPACE_XS)
            } else {
                rail.right(tokens::SPACE_XS)
            }
        })
    }
}
