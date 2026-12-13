use super::*;

impl SourceBrowserPanel {
    pub(super) fn body(&mut self, window: &mut Window, cx: &mut Context<Self>) -> Div {
        let root = div()
            .size_full()
            .flex()
            .flex_col()
            .bg(palette::bg_root())
            .track_focus(&self.focus)
            .on_action(cx.listener(|this, _: &FocusSearch, window, cx| {
                crate::query::search::focus_own(!this.source().is_empty(), &this.search, window, cx)
            }))
            .on_action(cx.listener(|this, _: &JumpToPlaying, _, cx| this.jump_to_playing(cx)))
            .on_key_down(
                cx.listener(|this, event: &KeyDownEvent, window, cx| {
                    this.on_key(event, window, cx)
                }),
            );

        if self.source().is_empty() {
            return root.child(self.picker(cx));
        }

        self.retry_if_back(cx);

        if let Some((seen, flags)) =
            rox_services::plugin_actions::flags_since(self.source(), self.flags_seen)
        {
            self.flags_seen = seen;
            self.listing.flags.extend(flags);
        }

        let failed = match self.listing.unavailable {
            Some(reason) => Some(self.unavailable_banner(reason)),

            None => self.listing.error.clone().map(|reason| {
                panel::banner(
                    Tone::Bad,
                    rox_i18n::t!("source-browser-failed", source = self.label.to_string()),
                    vec![reason.into()],
                )
            }),
        };
        let picked = self
            .failure
            .clone()
            .map(|(headline, reason)| panel::banner(Tone::Bad, headline, vec![reason.into()]));
        let notice = self.shown_notice().map(|notice| {
            let hide = self.hideable(notice).then(|| self.hide_notice_button(cx));

            notice_banner(notice, hide)
        });

        let view = div()
            .flex_1()
            .min_h_0()
            .flex()
            .flex_col()
            .child(self.breadcrumb(cx))
            .children(self.views_bar(cx))
            .children(self.fields_bar(cx))
            .children(
                [failed, picked, notice]
                    .into_iter()
                    .flatten()
                    .map(|banner| div().flex_none().p(tokens::SPACE_SM).child(banner)),
            )
            // Every context menu takes the same element id, so this one needs its own or neither
            // menu's clicks land.
            .children(self.now_playing(cx).map(|block| {
                let weak = cx.entity().downgrade();
                div()
                    .id("source-queue-menu")
                    .flex_none()
                    .child(block.context_menu(move |menu, window, cx| {
                        let Some(this) = weak.upgrade() else {
                            return menu;
                        };
                        this.update(cx, |this, cx| this.queue_row_menu(menu, window, cx))
                    }))
            }))
            // A menu per row shares one element state across the rows and never opens.
            .child(self.list(cx).context_menu({
                let weak = cx.entity().downgrade();
                move |menu, window, cx| {
                    let Some(this) = weak.upgrade() else {
                        return menu;
                    };
                    this.update(cx, |this, cx| this.row_menu(menu, window, cx))
                }
            }));

        root.child(self.header(window, cx))
            .child(self.loading_veil(view))
    }

    fn loading_veil(&self, view: Div) -> Div {
        let spinner = || Spinner::new().color(palette::accent().into());

        let shell = div().flex_1().min_h_0().relative().flex().flex_col();

        let Some(generation) = self.listing.navigating() else {
            let paging = self.listing.loading().then(|| {
                div()
                    .absolute()
                    .bottom(tokens::SPACE_MD)
                    .left_0()
                    .right_0()
                    .flex()
                    .justify_center()
                    .child(spinner().small())
            });

            return shell.child(view).children(paging);
        };

        let dimmed = if rox_core::settings::reduce_motion() {
            view.opacity(1. - VEIL).into_any_element()
        } else {
            view.with_animation(
                ElementId::NamedInteger("source-veil".into(), generation),
                Animation::new(Duration::from_secs_f32(tokens::EASE_SECS))
                    .with_easing(ease_out_quint()),
                |view, delta| view.opacity(1. - VEIL * delta),
            )
            .into_any_element()
        };

        shell.child(dimmed).child(
            div()
                .absolute()
                .inset_0()
                .flex()
                .items_center()
                .justify_center()
                .child(spinner()),
        )
    }

    fn header(&mut self, window: &mut Window, cx: &mut Context<Self>) -> Div {
        let order = self.order_button(window, cx);

        div()
            .flex_none()
            .flex()
            .flex_row()
            .items_center()
            .gap(tokens::SPACE_SM)
            .px(tokens::SPACE_SM)
            .py(tokens::SPACE_XS)
            .border_b_1()
            .border_color(palette::border())
            .child(self.source_mark(cx))
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .child(self.search.update(cx, |search, cx| search.element(cx))),
            )
            .children(order)
            .child(self.library_toggle(cx))
    }

    /// The order control, on a place the panel keeps an order for.
    fn order_button(&self, window: &mut Window, cx: &mut Context<Self>) -> Option<AnyElement> {
        if !self.holds_order(&self.listing.place) {
            return None;
        }

        let (order, field) = ordering::shown(&self.listing.order);

        Some(rox_panel_api::order::place_button(
            &self.order_control,
            order,
            field,
            |this: &mut Self, picked, cx| this.picked_order(picked, cx),
            window,
            cx,
        ))
    }

    fn library_toggle(&self, cx: &mut Context<Self>) -> SmallButton {
        let inside = self.listing.place.library;

        crate::settings::ui::small_button(
            rox_i18n::t!("source-browser-library"),
            icons::LIST_MUSIC,
            false,
            cx.listener(move |this, _, _, cx| {
                let to = match inside {
                    true => Place::default(),
                    false => Place::library(),
                };
                this.go(to, cx);
            }),
        )
        .keyed("source-library")
        .when(inside, |button| {
            button
                .bg(palette::alpha(palette::accent(), 0x26))
                .text_color(palette::text_bright())
        })
    }

    fn source_mark(&self, cx: &mut Context<Self>) -> AnyElement {
        let mark = div()
            .id("source-mark")
            .flex_none()
            .cursor_pointer()
            .on_click(
                cx.listener(|this, _: &gpui::ClickEvent, _, cx| this.go(Place::default(), cx)),
            );

        let Some(icon) = plugins::icon(self.source()) else {
            return mark
                .max_w(px(200.))
                .truncate()
                .text_sm()
                .text_color(palette::text_bright())
                .hover(|mark| mark.text_color(palette::accent()))
                .child(self.label.clone())
                .into_any_element();
        };

        let label = self.label.clone();
        mark.tooltip(move |window, cx| {
            gpui_component::tooltip::Tooltip::new(label.clone()).build(window, cx)
        })
        .child(
            svg()
                .path(icon)
                .size(px(18.))
                .text_color(palette::text_bright()),
        )
        .into_any_element()
    }

    fn views_bar(&self, cx: &mut Context<Self>) -> Option<Div> {
        if self.listing.views.is_empty() {
            return None;
        }

        let chips = self.listing.views.iter().enumerate().map(|(ix, view)| {
            let on = self.listing.view.as_deref() == Some(view.id.as_str());
            let id = view.id.clone();

            div()
                .id(("source-view", ix))
                .px(tokens::SPACE_SM)
                .py(px(2.))
                .rounded_full()
                .text_xs()
                .bg(match on {
                    true => palette::alpha(palette::accent(), 0x26),
                    false => palette::bg_control(),
                })
                .text_color(match on {
                    true => palette::text_bright(),
                    false => palette::text_secondary(),
                })
                .when(!on, |chip| {
                    chip.cursor_pointer()
                        .hover(|chip| chip.text_color(palette::text_bright()))
                        .on_click(cx.listener(move |this, _: &gpui::ClickEvent, _, cx| {
                            this.pick_view(id.clone(), cx)
                        }))
                })
                .child(SharedString::from(view.label.clone()))
        });

        Some(
            div()
                .flex_none()
                .flex()
                .flex_row()
                .flex_wrap()
                .gap(tokens::SPACE_XS)
                .px(tokens::SPACE_SM)
                .py(tokens::SPACE_XS)
                .border_b_1()
                .border_color(palette::border())
                .children(chips),
        )
    }

    fn fields_bar(&self, cx: &mut Context<Self>) -> Option<Div> {
        let actions = self.place_actions(cx);
        if self.listing.fields.is_empty() && actions.is_none() {
            return None;
        }

        let capped = self.listing.sorts_all_here()
            && self.listing.unread()
            && self.listing.entries.len() >= SORT_CAP;

        let sorted_by = match self.listing.order.first() {
            Some(SortLevel {
                by: SortBy::Field(id),
                ..
            }) if self.listing.order.len() == 1 => Some(id.as_str()),

            _ => None,
        };

        let headings = self.listing.fields.iter().enumerate().map(|(ix, field)| {
            let on = sorted_by == Some(field.id.as_str());
            let next = match on {
                true => Vec::new(),

                false => vec![SortLevel {
                    by: SortBy::Field(field.id.clone()),
                    descending: ordering::descends(field.kind),
                }],
            };

            div()
                .id(("source-field", ix))
                .flex_none()
                .w(FIELD_W)
                .flex()
                .justify_end()
                .truncate()
                .cursor_pointer()
                .text_color(match on {
                    true => palette::accent(),
                    false => palette::text_muted(),
                })
                .hover(|heading| heading.text_color(palette::text_bright()))
                .on_click(cx.listener(move |this, _: &gpui::ClickEvent, _, cx| {
                    this.sort_place(next.clone(), cx)
                }))
                .child(SharedString::from(field.label.clone()))
        });

        Some(
            div()
                .flex_none()
                .flex()
                .flex_row()
                .items_center()
                .gap(tokens::SPACE_SM)
                .px(tokens::SPACE_SM)
                .py(tokens::SPACE_XS)
                .text_xs()
                .border_b_1()
                .border_color(palette::border())
                .children(actions)
                .child(
                    div()
                        .flex_1()
                        .min_w_0()
                        .truncate()
                        .text_color(palette::text_faint())
                        .when(capped, |line| {
                            line.child(rox_i18n::t!(
                                "source-browser-sorted-first",
                                count = SORT_CAP as u64
                            ))
                        }),
                )
                .children(headings),
        )
    }

    pub(super) fn field_cells(&self, ix: usize) -> Vec<AnyElement> {
        let row = self.listing.values.get(ix);

        self.listing
            .fields
            .iter()
            .map(|field| {
                let text = row
                    .and_then(|row| value_of(row, &field.id))
                    .map(|value| fmt_field(field.kind, value))
                    .unwrap_or_default();

                div()
                    .flex_none()
                    .w(FIELD_W)
                    .flex()
                    .justify_end()
                    .truncate()
                    .text_xs()
                    .text_color(palette::text_muted())
                    .child(SharedString::from(text))
                    .into_any_element()
            })
            .collect()
    }

    fn now_playing(&self, cx: &mut Context<Self>) -> Option<Div> {
        let playing = self.playing.clone()?;
        let ours = |key: &TrackKey| key.source.as_ref() == self.source();
        if !self.listing.place.is_root()
            || !(ours(&playing) || self.up_next.iter().any(|(_, key)| ours(key)))
        {
            return None;
        }

        let heading = |text: SharedString| {
            div()
                .px(tokens::SPACE_SM)
                .pt(tokens::SPACE_SM)
                .pb(tokens::SPACE_XS)
                .text_xs()
                .font_weight(gpui::FontWeight::SEMIBOLD)
                .text_color(palette::text_muted())
                .child(text)
        };

        let now = self.state.player.read(cx).playing_entry();
        let back = self.back_link(&playing, cx);
        let title = div()
            .flex()
            .flex_row()
            .items_center()
            .justify_between()
            .child(heading(rox_i18n::t!("source-browser-now-playing")))
            .children(back);

        let block = div()
            .flex_none()
            .flex()
            .flex_col()
            .border_b_1()
            .border_color(palette::border())
            .child(title)
            .child(self.queue_row("source-now", 0, &playing, now, true, cx));

        if self.up_next.is_empty() {
            return Some(block);
        }

        let toggle = self.up_next_toggle(cx);
        if !self.up_next_open {
            return Some(block.child(self.up_next_line(toggle, cx)));
        }

        let next = self
            .up_next
            .iter()
            .enumerate()
            .map(|(ix, (entry, key))| {
                self.queue_row("source-next", ix, key, Some(*entry), false, cx)
            })
            .collect::<Vec<_>>();

        let title = div()
            .flex()
            .flex_row()
            .items_center()
            .justify_between()
            .pr(tokens::SPACE_XS)
            .child(heading(rox_i18n::t!("source-browser-up-next")))
            .child(toggle);

        Some(block.child(title).children(next))
    }

    fn up_next_toggle(&self, cx: &mut Context<Self>) -> IconButton {
        let icon = match self.up_next_open {
            true => icons::CHEVRON_UP,
            false => icons::CHEVRON_DOWN,
        };

        let panel = cx.entity().downgrade();
        icon_button(icon, false, move |_, _, cx| {
            panel
                .update(cx, |this, cx| {
                    this.up_next_open = !this.up_next_open;
                    cx.notify();
                })
                .ok();
        })
        .keyed("source-up-next-toggle")
    }

    fn up_next_line(&self, toggle: IconButton, cx: &mut Context<Self>) -> Div {
        let (entry, key) = self.up_next[0].clone();
        let (title, artist) = self.queue_tags(&key, cx);
        let art = self.art_sized(&self.queue_art_key(&key), icons::MUSIC, UP_NEXT_ART, cx);
        let picked = Some(entry) == self.queue_picked;

        let row = div()
            .id(("source-next", 0usize))
            .flex_1()
            .min_w_0()
            .h_full()
            .flex()
            .flex_row()
            .items_center()
            .gap(tokens::SPACE_SM)
            .pl(tokens::SPACE_SM)
            .text_xs()
            .when(picked, |row| {
                row.bg(palette::alpha(palette::accent(), 0x26))
            })
            .child(
                div()
                    .flex_none()
                    .font_weight(gpui::FontWeight::SEMIBOLD)
                    .text_color(palette::text_muted())
                    .child(rox_i18n::t!("source-browser-up-next")),
            )
            .child(art)
            .child(
                div()
                    .min_w_0()
                    .truncate()
                    .text_color(palette::text())
                    .child(SharedString::from(title)),
            )
            .when(!artist.is_empty(), |row| {
                row.child(
                    div()
                        .min_w_0()
                        .truncate()
                        .text_color(palette::text_muted())
                        .child(SharedString::from(artist)),
                )
            });

        div()
            .flex_none()
            .h(UP_NEXT_LINE_H)
            .flex()
            .flex_row()
            .items_center()
            .gap(tokens::SPACE_XS)
            .pr(tokens::SPACE_XS)
            .child(self.queue_presses(row, &key, Some(entry), cx))
            .child(toggle)
    }

    fn back_link(&self, playing: &TrackKey, cx: &mut Context<Self>) -> Option<AnyElement> {
        let from = self.played_from.as_ref()?;
        if playing.source.as_ref() != self.source()
            || !from.keys.contains(playing.path.to_string_lossy().as_ref())
        {
            return None;
        }

        let name: SharedString = match (&from.place.query, from.place.trail.last()) {
            (Some(query), _) => rox_i18n::t!("source-browser-results", query = query.clone()),
            (None, Some(crumb)) => crumb.title.clone().into(),
            (None, None) => return None,
        };

        Some(
            div()
                .id("source-back-to-playing")
                .flex()
                .flex_row()
                .items_center()
                .gap(px(2.))
                .min_w_0()
                .mx(tokens::SPACE_SM)
                .mt(tokens::SPACE_SM)
                .mb(tokens::SPACE_XS)
                .px(tokens::SPACE_XS)
                .rounded(tokens::RADIUS)
                .cursor_pointer()
                .text_xs()
                .text_color(palette::text_muted())
                .hover(|link| {
                    link.bg(palette::bg_control_hover())
                        .text_color(palette::text())
                })
                .on_click(cx.listener(|this, _: &gpui::ClickEvent, _, cx| this.back_to_playing(cx)))
                .child(div().min_w_0().truncate().child(name))
                .child(
                    svg()
                        .flex_none()
                        .path(icons::CHEVRON_RIGHT)
                        .size(px(12.))
                        .text_color(palette::text_muted()),
                )
                .into_any_element(),
        )
    }

    pub(super) fn playing_art(&self, key: &str, cx: &mut Context<Self>) -> AnyElement {
        let feed = self.state.player.read(cx).feed();
        div()
            .relative()
            .flex_none()
            .size(ART)
            .child(self.art(key, icons::MUSIC, cx))
            .child(playing_bars::overlay(self.bars.clone(), feed, ART))
            .into_any_element()
    }

    fn queue_art_key(&self, key: &TrackKey) -> String {
        match key.source.as_ref() == self.source() {
            true => key.path.to_string_lossy().into_owned(),
            false => String::new(),
        }
    }

    fn queue_tags(&self, key: &TrackKey, cx: &mut Context<Self>) -> (String, String) {
        match self.state.library.read(cx).meta_for_key(key) {
            Some(meta) => (meta.title, meta.artist),
            None => (key.path.to_string_lossy().into_owned(), String::new()),
        }
    }

    fn queue_row(
        &self,
        id: &'static str,
        ix: usize,
        key: &TrackKey,
        entry: Option<u64>,
        now: bool,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let (title, artist) = self.queue_tags(key, cx);

        let path = self.queue_art_key(key);
        let art = match now {
            true => self.playing_art(&path, cx),
            false => self.art(&path, icons::MUSIC, cx),
        };

        let picked = entry.is_some() && entry == self.queue_picked;
        let row = div()
            .id((id, ix))
            .h(ROW_H)
            .flex_none()
            .flex()
            .flex_row()
            .items_center()
            .gap(tokens::SPACE_SM)
            .px(tokens::SPACE_SM)
            .when(picked, |row| {
                row.bg(palette::alpha(palette::accent(), 0x26))
            })
            .child(art)
            .child(Self::two_lines(title.into(), artist.into(), now, false));

        self.queue_presses(row, key, entry, cx).into_any_element()
    }

    fn queue_presses(
        &self,
        row: gpui::Stateful<Div>,
        key: &TrackKey,
        entry: Option<u64>,
        cx: &mut Context<Self>,
    ) -> gpui::Stateful<Div> {
        row.on_mouse_down(MouseButton::Right, {
            let key = key.clone();
            cx.listener(move |this, _: &MouseDownEvent, window, cx| {
                if let Some(entry) = entry {
                    window.focus(&this.focus);
                    this.pick_queued(entry, cx);
                }

                let entry = entry.or_else(|| this.state.player.read(cx).playing_entry());
                this.queue_menu = entry.map(|entry| (entry, key.clone()));
            })
        })
        .when_some(entry, |row, entry| {
            row.cursor_pointer()
                .hover(|row| row.bg(palette::bg_control_hover()))
                .on_mouse_down(
                    MouseButton::Left,
                    cx.listener(move |this, event: &MouseDownEvent, window, cx| {
                        window.focus(&this.focus);
                        match event.click_count > 1 {
                            true => this.play_queued_entry(entry, cx),
                            false => this.pick_queued(entry, cx),
                        }
                    }),
                )
        })
    }

    fn pick_queued(&mut self, entry: u64, cx: &mut Context<Self>) {
        self.selected.clear();
        self.anchor = None;
        self.cursor = None;
        self.queue_picked = Some(entry);
        cx.notify();
    }

    fn play_queued_entry(&mut self, entry: u64, cx: &mut Context<Self>) {
        self.queue_picked = None;

        let player = self.state.player.read(cx);
        player.play_queued(entry);
        if !player.is_playing() {
            player.toggle_pause();
        }

        cx.notify();
    }

    fn queue_row_menu(
        &mut self,
        menu: PopupMenu,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> PopupMenu {
        let Some((entry, key)) = self.queue_menu.clone() else {
            return self.dropdown_menu(menu, window, cx);
        };

        let panel = cx.entity().downgrade();
        let play = move |_: &mut Window, cx: &mut App| {
            panel
                .update(cx, |this, cx| this.play_queued_entry(entry, cx))
                .ok();
        };

        let on_play = play.clone();
        let player = self.state.player.clone();
        let mut menu = menu
            .item(
                PopupMenuItem::new(rox_i18n::t!("library-play"))
                    .icon(Icon::default().path(icons::PLAY))
                    .on_click(move |_, window, cx| on_play(window, cx)),
            )
            .item(
                PopupMenuItem::new(rox_i18n::t!("queue-remove", count = 1u64))
                    .icon(Icon::default().path(icons::CLOSE))
                    .on_click(move |_, _, cx| {
                        player.read(cx).remove_many_from_queue(vec![entry]);
                    }),
            );

        let similar = self.similar_from_key(&key, cx);
        match self.state.library.read(cx).id_for_key(&key) {
            Some(id) => {
                menu = panel::track_actions_with(
                    menu.separator(),
                    self.state.clone(),
                    vec![id],
                    rox_i18n::t!("queue-play-now"),
                    panel::Extras {
                        after_next: similar,
                        ..panel::Extras::default()
                    },
                    window,
                    cx,
                    play,
                );
            }

            None => menu = menu.when_some(similar, |menu, item| menu.item(item)),
        }

        self.dropdown_menu(menu.separator(), window, cx)
    }

    fn similar_from_key(&self, key: &TrackKey, cx: &mut Context<Self>) -> Option<PopupMenuItem> {
        if key.source.as_ref() != self.source() || !plugins::has_radio(self.source()) {
            return None;
        }

        let item = key.path.to_string_lossy().into_owned();
        let track = rox_library::store::open(&self.state.library.read(cx).db_path())
            .ok()
            .and_then(|conn| members::track(&conn, self.source(), &item).ok().flatten())?;

        let panel = cx.entity().downgrade();
        Some(
            PopupMenuItem::new(rox_i18n::t!("library-play-similar"))
                .icon(Icon::default().path(icons::RADIO))
                .on_click(move |_, window, cx| {
                    let (busy, title) = (track.key.clone(), track.title.clone());
                    let seed = RadioSeed::Track(track.clone());
                    let origin = window.window_handle();
                    panel
                        .update(cx, |this, cx| {
                            this.play_similar(seed, busy, title, origin, cx)
                        })
                        .ok();
                }),
        )
    }
}
