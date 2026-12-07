use super::*;

impl SourceBrowserPanel {
    pub(super) fn pick_view(&mut self, view: String, cx: &mut Context<Self>) {
        let mut place = self.listing.place.clone();
        place.view = Some(view);
        self.go(place, cx);
    }

    pub(super) fn breadcrumb(&self, cx: &mut Context<Self>) -> Div {
        let place = &self.listing.place;

        let top = match place.library {
            true => rox_i18n::t!("source-browser-library"),
            false => rox_i18n::t!("source-browser-home"),
        };
        let mut crumbs: Vec<(Option<usize>, SharedString)> = vec![(Some(0), top)];

        crumbs.extend(place.trail.iter().enumerate().map(|(ix, crumb)| {
            let title = match &crumb.query {
                Some(query) => rox_i18n::t!("source-browser-results", query = query.clone()),
                None => SharedString::from(crumb.title.clone()),
            };
            (Some(ix + 1), title)
        }));

        if let Some(query) = &place.query {
            crumbs.push((
                None,
                rox_i18n::t!("source-browser-results", query = query.clone()),
            ));
        }

        let last = crumbs.len() - 1;
        let row = div()
            .flex_none()
            .flex()
            .flex_row()
            .items_center()
            .gap(tokens::SPACE_XS)
            .px(tokens::SPACE_SM)
            .py(tokens::SPACE_XS)
            .min_w_0()
            .overflow_hidden()
            .text_xs()
            .border_b_1()
            .border_color(palette::border());

        crumbs
            .into_iter()
            .enumerate()
            .fold(row, |row, (ix, (depth, title))| {
                let crumb = div()
                    .id(("source-crumb", ix))
                    .flex_shrink()
                    .min_w_0()
                    .truncate()
                    .text_color(match ix == last {
                        true => palette::text(),
                        false => palette::text_muted(),
                    })
                    .child(title);

                let crumb = match depth {
                    Some(depth) => crumb
                        .cursor_pointer()
                        .hover(|crumb| crumb.text_color(palette::text_bright()))
                        .on_click(cx.listener(move |this, _, _, cx| this.go_up(depth, cx))),

                    None => crumb,
                };

                let row = match ix {
                    0 => row,
                    _ => row.child(
                        svg()
                            .flex_none()
                            .path(icons::CHEVRON_RIGHT)
                            .size(px(12.))
                            .text_color(palette::text_faint()),
                    ),
                };
                row.child(crumb)
            })
    }

    pub(super) fn list(&mut self, cx: &mut Context<Self>) -> Div {
        let count = self.listing.entries.len();

        let list = if count == 0 {
            self.empty_state()
        } else {
            let visuals = Rc::new(layout(&self.listing.entries, self.columns()));
            let line_h = self.line_tile() + (SHELF_H - TILE);
            let sizes: Rc<Vec<gpui::Size<Pixels>>> = Rc::new(
                visuals
                    .iter()
                    .map(|visual| match visual {
                        Visual::Row(_) => size(px(1.), ROW_H),
                        Visual::Shelf(_) => size(px(1.), SHELF_H),
                        Visual::Line(_) => size(px(1.), line_h),
                    })
                    .collect(),
            );

            div()
                .flex_1()
                .min_h_0()
                .w_full()
                .relative()
                .flex()
                .flex_col()
                .child(
                    v_virtual_list(
                        cx.entity(),
                        "source-rows",
                        sizes,
                        move |this, range, _, cx| this.rows(&visuals, range, cx),
                    )
                    .track_scroll(&self.scroll)
                    .flex_1()
                    .w_full(),
                )
                .child(
                    canvas(|_, _, _| (), {
                        let flick = self.flick.clone();
                        let shelf = self
                            .flicking
                            .and_then(|start| self.shelves.get(&start).cloned());
                        let weak = cx.entity().downgrade();

                        move |_, _, window, _| {
                            let Some(shelf) = shelf else {
                                return;
                            };

                            panel::flick_on_paint_axis(
                                &flick,
                                Axis::Horizontal,
                                window,
                                move |d, cx| {
                                    slide(&shelf, px(d));
                                    if let Some(this) = weak.upgrade() {
                                        this.update(cx, |_, cx| cx.notify());
                                    }
                                },
                            );
                        }
                    })
                    .absolute()
                    .size_full(),
                )
        };

        list.capture_any_mouse_down(cx.listener(|this, event: &MouseDownEvent, _, _| {
            if event.button == MouseButton::Right {
                this.menu_row = None;
            }
        }))
    }

    fn rows(
        &mut self,
        visuals: &[Visual],
        range: std::ops::Range<usize>,
        cx: &mut Context<Self>,
    ) -> Vec<AnyElement> {
        if range.end + PAGE_AHEAD >= visuals.len() {
            self.load_more(cx);
        }

        let measured = self.scroll.base_handle().bounds().size.width;
        if measured > px(0.) && measured != self.width {
            self.width = measured;
            cx.notify();
        }

        visuals[range.start.min(visuals.len())..range.end.min(visuals.len())]
            .iter()
            .filter_map(|visual| {
                let (first, element) = match visual {
                    Visual::Row(ix) => (*ix, self.row(visuals, *ix, cx)?),
                    Visual::Shelf(entries) => (entries.start, self.shelf(entries.clone(), cx)),
                    Visual::Line(entries) => (entries.start, self.line(entries.clone(), cx)),
                };

                Some(match self.fade(first) {
                    Some(opacity) => div()
                        .w_full()
                        .opacity(opacity)
                        .child(element)
                        .into_any_element(),
                    None => element,
                })
            })
            .collect()
    }

    fn fade(&self, ix: usize) -> Option<f32> {
        let (from, at) = self.fresh?;
        let t = rox_core::settings::motion_progress(at, tokens::EASE_SECS);

        (ix >= from && t < 1.).then(|| gpui::ease_in_out(t))
    }

    pub(super) fn fading(&self) -> bool {
        self.fresh
            .is_some_and(|(_, at)| rox_core::settings::motion_progress(at, tokens::EASE_SECS) < 1.)
    }

    fn row(&mut self, visuals: &[Visual], ix: usize, cx: &mut Context<Self>) -> Option<AnyElement> {
        let entry = self.listing.entries.get(ix)?.clone();
        Some(match entry {
            Entry::Node {
                id,
                title,
                subtitle,
                collection,
                kind,
                art,
                ..
            } => self.node_row(ix, id, title, subtitle, collection, kind, art, cx),

            Entry::Track(track) => self.track_row(ix, &track, cx),

            Entry::Section { title, .. } => {
                self.section_row(ix, title, shelf_under(visuals, ix), cx)
            }
        })
    }

    fn row_shell(&self, ix: usize, cx: &mut Context<Self>) -> gpui::Stateful<Div> {
        let selected = self.selected.contains(&ix);

        let row = div()
            .id(("source-row", ix))
            .h(ROW_H)
            .w_full()
            .min_w_0()
            .flex()
            .flex_row()
            .items_center()
            .gap(tokens::SPACE_SM)
            .px(tokens::SPACE_SM)
            .cursor_pointer()
            .when(selected, |row| {
                row.bg(palette::alpha(palette::accent(), 0x26))
            })
            .hover(|row| row.bg(palette::bg_control_hover()));

        Self::pressable(row, ix, cx)
    }

    fn pressable<E: InteractiveElement>(element: E, ix: usize, cx: &mut Context<Self>) -> E {
        element
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(move |this, event: &MouseDownEvent, window, cx| {
                    window.focus(&this.focus);
                    if event.click_count == 1 {
                        this.select(ix, event.modifiers, cx);
                    }
                }),
            )
            .on_mouse_down(
                MouseButton::Right,
                cx.listener(move |this, _: &MouseDownEvent, window, cx| {
                    this.menu_row = Some(ix);
                    if !this.selected.contains(&ix) {
                        window.focus(&this.focus);
                        this.select(ix, Modifiers::default(), cx);
                    }
                }),
            )
    }

    pub(super) fn columns(&self) -> usize {
        if self.width <= px(0.) {
            return FALLBACK_COLS;
        }

        let room = self.width - tokens::SPACE_SM * 2. + tokens::SPACE_MD;
        ((room / (TILE + tokens::SPACE_MD)).floor() as usize).max(1)
    }

    fn line_tile(&self) -> Pixels {
        if self.width <= px(0.) {
            return TILE;
        }

        let cols = self.columns() as f32;
        let room = self.width - tokens::SPACE_SM * 2. - tokens::SPACE_MD * (cols - 1.);
        px((f32::from(room) / cols).max(f32::from(TILE)))
    }

    fn strip(tiles: Vec<AnyElement>, height: Pixels) -> Div {
        div()
            .h(height)
            .w_full()
            .flex()
            .flex_row()
            .gap(tokens::SPACE_MD)
            .px(tokens::SPACE_SM)
            .pt(tokens::SPACE_XS)
            .children(tiles)
    }

    fn shelf(&mut self, entries: std::ops::Range<usize>, cx: &mut Context<Self>) -> AnyElement {
        let handle = self.shelves.entry(entries.start).or_default().clone();
        let tiles: Vec<AnyElement> = entries
            .clone()
            .filter_map(|ix| self.tile(ix, TILE, cx))
            .collect();

        let view = cx.entity_id();
        let sideways = handle.clone();
        let start = entries.start;
        let mut shelf = Self::strip(tiles, SHELF_H)
            .id(("source-shelf", start))
            .overflow_x_scroll()
            .track_scroll(&handle)
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(move |this, event: &MouseDownEvent, _, cx| {
                    this.flick.begin(event.position.x);
                    this.flicking = Some(start);
                    cx.notify();
                }),
            )
            .on_scroll_wheel(move |event: &gpui::ScrollWheelEvent, _, cx| {
                if !event.modifiers.shift {
                    return;
                }

                let delta = event.delta.pixel_delta(px(20.));
                slide(&sideways, if delta.x == px(0.) { delta.y } else { delta.x });

                cx.stop_propagation();
                cx.notify(view);
            });

        shelf.style().restrict_scroll_to_axis = Some(true);

        shelf.into_any_element()
    }

    fn line(&mut self, entries: std::ops::Range<usize>, cx: &mut Context<Self>) -> AnyElement {
        let side = self.line_tile();
        let tiles: Vec<AnyElement> = entries
            .clone()
            .filter_map(|ix| self.tile(ix, side, cx))
            .collect();

        Self::strip(tiles, side + (SHELF_H - TILE))
            .id(("source-line", entries.start))
            .into_any_element()
    }

    pub(super) fn coast(&mut self, window: &mut Window) {
        let dt = self.flick_tick.elapsed().as_secs_f32().min(0.05);
        self.flick_tick = Instant::now();

        let Some(shelf) = self.flicking.and_then(|start| self.shelves.get(&start)) else {
            return;
        };

        if let Some(d) = self.flick.coast(dt, rox_core::settings::reduce_motion()) {
            slide(shelf, px(d));
            window.request_animation_frame();
        }
    }

    fn tile(&self, ix: usize, side: Pixels, cx: &mut Context<Self>) -> Option<AnyElement> {
        let (title, second, art, glyph, node, keep) = match self.listing.entries.get(ix)? {
            Entry::Node {
                id,
                title,
                subtitle,
                art,
                kind,
                collection,
                ..
            } => (
                title.clone(),
                subtitle.clone(),
                art.clone(),
                node_glyph(*kind, *collection),
                true,
                collection.then(|| {
                    let synced = self.is_synced(id);
                    self.keep_button(ix, id, title, synced, KeepOn::Tile, cx)
                }),
            ),

            Entry::Track(track) => (
                track.title.clone(),
                track.artist.clone(),
                track.key.clone(),
                icons::MUSIC,
                false,
                None,
            ),

            Entry::Section { .. } => return None,
        };

        let selected = self.selected.contains(&ix);
        let cover = div()
            .relative()
            .child(self.art_sized(&art, glyph, side, cx))
            .when(selected, |cover| {
                cover.child(
                    div()
                        .absolute()
                        .inset_0()
                        .border_2()
                        .rounded(tokens::RADIUS)
                        .border_color(palette::accent()),
                )
            })
            .children(keep.map(|keep| {
                div()
                    .absolute()
                    .top(tokens::SPACE_XS)
                    .right(tokens::SPACE_XS)
                    .child(keep)
            }));

        let tile = div()
            .id(("source-tile", ix))
            .group(NODE_TILE)
            .flex_none()
            .w(side)
            .flex()
            .flex_col()
            .gap(px(2.))
            .cursor_pointer()
            .child(cover)
            .child(
                div()
                    .truncate()
                    .text_sm()
                    .text_color(palette::text())
                    .child(SharedString::from(title)),
            )
            .child(
                div()
                    .truncate()
                    .text_xs()
                    .text_color(palette::text_muted())
                    .child(SharedString::from(second)),
            )
            .on_click(cx.listener(move |this, event: &gpui::ClickEvent, _, cx| {
                if this.flicking.is_some() && this.flick.scrolled() {
                    return;
                }

                if node || event.click_count() >= 2 {
                    this.activate(ix, cx);
                }
            }));

        Some(Self::pressable(tile, ix, cx).into_any_element())
    }

    pub(super) fn two_lines(
        title: SharedString,
        second: SharedString,
        playing: bool,
        busy: bool,
    ) -> Div {
        let title = div()
            .flex()
            .flex_row()
            .items_center()
            .gap_1()
            .min_w_0()
            .when(busy, |line| {
                line.child(Spinner::new().xsmall().color(palette::accent().into()))
            })
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .truncate()
                    .text_sm()
                    .text_color(match playing {
                        true => palette::accent(),
                        false => palette::text(),
                    })
                    .child(title),
            );

        div()
            .flex_1()
            .min_w_0()
            .flex()
            .flex_col()
            .gap(px(1.))
            .child(title)
            .when(!second.is_empty(), |lines| {
                lines.child(
                    div()
                        .truncate()
                        .text_xs()
                        .text_color(palette::text_muted())
                        .child(second),
                )
            })
    }

    fn glyph(path: &'static str) -> AnyElement {
        svg()
            .flex_none()
            .path(path)
            .size(px(16.))
            .text_color(palette::text_faint())
            .into_any_element()
    }

    #[allow(clippy::too_many_arguments)]
    fn node_row(
        &self,
        ix: usize,
        id: String,
        title: String,
        subtitle: String,
        collection: bool,
        kind: Option<NodeKind>,
        art: String,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let synced = self.is_synced(&id);

        // Plugin text renders as it came, never through the translator.
        let second = match (synced, self.members.get(&id)) {
            (true, Some(&count)) if !self.syncing.contains(&id) => kept_line(&subtitle, count),
            _ => SharedString::from(subtitle),
        };

        let glyph = node_glyph(kind, collection);

        let keep = collection.then(|| self.keep_button(ix, &id, &title, synced, KeepOn::Row, cx));

        self.row_shell(ix, cx)
            .group(NODE_ROW)
            .on_click(cx.listener(move |this, _: &gpui::ClickEvent, _, cx| this.activate(ix, cx)))
            .child(self.art(&art, glyph, cx))
            .child(Self::two_lines(
                title.into(),
                second,
                false,
                self.picking.contains(&id),
            ))
            .children(keep)
            .child(Self::glyph(icons::CHEVRON_RIGHT))
            .children(self.field_cells(ix))
            .into_any_element()
    }

    fn keep_button(
        &self,
        ix: usize,
        id: &str,
        title: &str,
        synced: bool,
        on: KeepOn,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let syncing = self.syncing.contains(id);
        let kept = self.kept_look(ix).unwrap_or_else(|| SyncedCollection {
            id: id.to_string(),
            title: title.to_string(),
            ..SyncedCollection::default()
        });

        let tip = match synced {
            true => rox_i18n::t!("source-browser-synced"),
            false => rox_i18n::t!("source-browser-sync"),
        };

        let face = match syncing {
            true => Spinner::new()
                .xsmall()
                .color(palette::accent().into())
                .into_any_element(),

            false => svg()
                .path(match (on, synced) {
                    (KeepOn::Tile, false) => icons::PLUS,
                    _ => icons::CHECK,
                })
                .size(px(14.))
                .text_color(match synced {
                    true => palette::accent(),
                    false => palette::text_muted(),
                })
                .into_any_element(),
        };

        let (element, group) = match on {
            KeepOn::Row => ("source-keep", NODE_ROW),
            KeepOn::Tile => ("source-tile-keep", NODE_TILE),
        };

        div()
            .id((element, ix))
            .flex_none()
            .size(px(24.))
            .flex()
            .items_center()
            .justify_center()
            .rounded(tokens::RADIUS)
            .cursor_pointer()
            .map(|button| match (on, synced) {
                (KeepOn::Tile, _) => button
                    .bg(palette::bg_menu_opaque())
                    .hover(|button| button.bg(palette::bg_control_hover_opaque())),

                (KeepOn::Row, true) => button
                    .bg(palette::alpha(palette::accent(), 0x26))
                    .hover(|button| button.bg(palette::bg_control_hover())),

                (KeepOn::Row, false) => {
                    button.hover(|button| button.bg(palette::bg_control_hover()))
                }
            })
            .when(!synced && !syncing, |button| {
                button
                    .opacity(0.)
                    .group_hover(group, |button| button.opacity(1.))
            })
            .tooltip(move |window, cx| {
                gpui_component::tooltip::Tooltip::new(tip.clone()).build(window, cx)
            })
            .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
            .on_click(cx.listener(move |this, _: &gpui::ClickEvent, _, cx| {
                if !this.syncing.contains(&kept.id) {
                    this.set_synced(kept.clone(), !synced, cx);
                }
            }))
            .child(face)
            .into_any_element()
    }

    fn held(&self, key: &str, cx: &App) -> Held {
        let Some(id) = self.ids.get(key).copied() else {
            return Held::Out;
        };

        let library = self.state.library.read(cx);
        match (library.is_saved(id), library.in_library(id)) {
            (true, _) => Held::Saved,
            (false, true) => Held::Kept,
            (false, false) => Held::Out,
        }
    }

    fn track_check(&self, ix: usize, track: &PluginTrack, cx: &mut Context<Self>) -> AnyElement {
        let held = self.held(&track.key, cx);

        let tip = match held {
            Held::Out => rox_i18n::t!("source-browser-track-save"),
            Held::Saved => rox_i18n::t!("source-browser-track-saved"),
            Held::Kept => rox_i18n::t!("source-browser-track-kept"),
        };

        let face = svg()
            .path(icons::CHECK)
            .size(px(14.))
            .text_color(match held {
                Held::Out => palette::text_muted(),
                Held::Saved | Held::Kept => palette::accent(),
            });

        let button = div()
            .id(("source-track-check", ix))
            .flex_none()
            .size(px(24.))
            .flex()
            .items_center()
            .justify_center()
            .rounded(tokens::RADIUS)
            .tooltip(move |window, cx| {
                gpui_component::tooltip::Tooltip::new(tip.clone()).build(window, cx)
            })
            .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
            .child(face);

        let panel = cx.entity().downgrade();
        let (picked, key) = (track.clone(), track.key.clone());

        match held {
            Held::Out => button
                .cursor_pointer()
                .opacity(0.)
                .group_hover(TRACK_ROW, |button| button.opacity(1.))
                .hover(|button| button.bg(palette::bg_control_hover()))
                .on_click(move |_, _, cx| {
                    let tracks = vec![picked.clone()];
                    panel.update(cx, |this, cx| this.save(tracks, cx)).ok();
                }),

            Held::Saved => button
                .cursor_pointer()
                .bg(palette::alpha(palette::accent(), 0x26))
                .hover(|button| button.bg(palette::bg_control_hover()))
                .on_click(move |_, _, cx| {
                    let paths = vec![key.clone()];
                    panel.update(cx, |this, cx| this.unsave(paths, cx)).ok();
                }),

            Held::Kept => button.bg(palette::alpha(palette::accent(), 0x26)),
        }
        .into_any_element()
    }

    fn section_row(
        &mut self,
        ix: usize,
        title: String,
        shelf: Option<std::ops::Range<usize>>,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let cols = self.columns();
        let arrows = shelf.filter(|run| run.len() > cols).map(|run| {
            let handle = self.shelves.entry(run.start).or_default().clone();
            let page = (TILE + tokens::SPACE_MD) * cols as f32;
            let view = cx.entity_id();

            let arrow = move |icon: &'static str, id: &'static str, by: Pixels| {
                let handle = handle.clone();
                icon_button(icon, false, move |_, _, cx| {
                    slide(&handle, by);
                    cx.notify(view);
                })
                .keyed((id, ix))
            };

            div()
                .flex()
                .flex_row()
                .gap(px(2.))
                .child(arrow(icons::CHEVRON_LEFT, "source-shelf-back", page))
                .child(arrow(icons::CHEVRON_RIGHT, "source-shelf-on", -page))
        });

        div()
            .id(("source-section", ix))
            .h(ROW_H)
            .w_full()
            .flex()
            .flex_row()
            .items_end()
            .justify_between()
            .px(tokens::SPACE_SM)
            .pb(tokens::SPACE_XS)
            .text_xs()
            .font_weight(gpui::FontWeight::SEMIBOLD)
            .text_color(palette::text_muted())
            .child(SharedString::from(title))
            .children(arrows)
            .into_any_element()
    }

    fn track_row(&self, ix: usize, track: &PluginTrack, cx: &mut Context<Self>) -> AnyElement {
        let key = self.key_for(&track.key);
        let playing = self.playing.as_ref() == Some(&key);
        let busy = self.picking.contains(&track.key) || self.opening.as_ref() == Some(&key);

        let duration = match track.duration_ms {
            0 => SharedString::default(),
            ms => fmt_time(f64::from(ms) / 1000.0).into(),
        };

        let album = self
            .listing
            .place
            .node()
            .is_some_and(|crumb| crumb.kind == Some(NodeKind::Album));
        let number = album.then(|| {
            div()
                .flex_none()
                .w(TRACK_NO_W)
                .text_right()
                .text_xs()
                .text_color(palette::text_muted())
                .child(fmt_track_no(track.track_no))
        });

        let check = self.track_check(ix, track, cx);

        self.row_shell(ix, cx)
            .group(TRACK_ROW)
            .on_click(cx.listener(move |this, event: &gpui::ClickEvent, _, cx| {
                if event.click_count() >= 2 {
                    this.activate(ix, cx);
                }
            }))
            .children(number)
            .child(match playing {
                true => self.playing_art(&track.key, cx),
                false => self.art(&track.key, icons::MUSIC, cx),
            })
            .child(Self::two_lines(
                track.title.clone().into(),
                track.artist.clone().into(),
                playing,
                busy,
            ))
            .child(check)
            .child(
                div()
                    .flex_none()
                    .text_xs()
                    .text_color(palette::text_muted())
                    .child(duration),
            )
            .children(self.field_cells(ix))
            .into_any_element()
    }

    pub(super) fn art(
        &self,
        key: &str,
        placeholder: &'static str,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        self.art_sized(key, placeholder, ART, cx)
    }

    pub(super) fn art_sized(
        &self,
        key: &str,
        placeholder: &'static str,
        side: Pixels,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let source = self.config.source.clone();
        let thumb = match key.is_empty() {
            true => Thumb::Missing,
            false => self
                .state
                .thumbs
                .update(cx, |thumbs, cx| thumbs.get_plugin(&source, key, cx)),
        };

        match thumb {
            // gpui paints a covering image past its own bounds, so the box around it clips.
            Thumb::Ready(image) => div()
                .flex_none()
                .size(side)
                .overflow_hidden()
                .rounded(tokens::RADIUS)
                .child(
                    img(image)
                        .size_full()
                        .object_fit(ObjectFit::Cover)
                        .rounded(tokens::RADIUS),
                )
                .into_any_element(),

            _ => div()
                .flex_none()
                .size(side)
                .flex()
                .items_center()
                .justify_center()
                .rounded(tokens::RADIUS)
                .bg(palette::bg_control())
                .child(Self::glyph(placeholder))
                .into_any_element(),
        }
    }

    pub(super) fn unavailable_banner(&self, reason: Unavailable) -> Div {
        let source = self.label.to_string();
        let headline = match reason {
            Unavailable::PluginsOff => rox_i18n::t!("source-browser-plugins-off"),
            Unavailable::SwitchedOff => {
                rox_i18n::t!("source-browser-switched-off", source = source)
            }
            Unavailable::Changed => rox_i18n::t!("source-browser-changed", source = source),
            Unavailable::Missing => rox_i18n::t!("source-browser-missing", source = source),
            Unavailable::Failed => rox_i18n::t!("source-browser-cant-load", source = source),
            Unavailable::Stopped => rox_i18n::t!("source-browser-stopped", source = source),
        };

        panel::banner(Tone::Warn, headline, Vec::new()).child(open_plugins_button())
    }

    pub(super) fn hideable(&self, notice: &Notice) -> bool {
        !notice.setup && !self.listing.place.library && !self.listing.entries.is_empty()
    }

    pub(super) fn shown_notice(&self) -> Option<&Notice> {
        self.listing
            .notice
            .as_ref()
            .filter(|notice| self.config.notice || !self.hideable(notice))
    }

    pub(super) fn hide_notice_button(&self, cx: &mut Context<Self>) -> SmallButton {
        let this = cx.entity().downgrade();

        crate::settings::ui::small_button(
            rox_i18n::t!("source-browser-hide-notice"),
            icons::CLOSE,
            false,
            move |_, _, cx| {
                this.update(cx, |this, cx| {
                    this.config.notice = false;
                    cx.notify();
                })
                .ok();
            },
        )
    }

    fn empty_state(&self) -> Div {
        let text = match self.listing.loading() || self.shown_notice().is_some() {
            true => SharedString::default(),
            false => rox_i18n::t!("source-browser-empty"),
        };

        div()
            .flex_1()
            .flex()
            .items_center()
            .justify_center()
            .p(tokens::SPACE_MD)
            .text_sm()
            .text_color(palette::text_muted())
            .child(text)
    }
}
