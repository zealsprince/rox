use std::sync::Arc;

use gpui::{
    App, Bounds, Context, Div, Entity, EntityId, Image, ObjectFit, Pixels, ScrollHandle,
    SharedString, Subscription, Task, WeakEntity, Window, div, img, prelude::*, px, size,
};
use gpui_component::Sizable as _;
use gpui_component::input::{Input, InputEvent, InputState};

use crate::cover::editor::{CoverEditor, decode, sniff_mime};
use crate::matching::{Phase, note, open_or_focus};
use rox_design::assets::icons;
use rox_design::{palette, tokens};
use rox_library::cue::TrackKey;
use rox_library::text_tags::first_name;
use rox_net::providers::{self, ArtCandidate, TrackQuery};
use rox_panel_kit::PlaceholderKey as _;
use rox_panel_kit::ui::{self as settings_ui, SECTION_GAP, footer_buttons, section, window_footer};
use rox_services::album_cover::{self, Album, Picture};
use rox_services::backdrop::{NowPlayingArt, WindowBackdrop};
use rox_services::catalog::Library;

const DEFAULT_SIZE: (f32, f32) = (720., 560.);

/// The narrowest a tile gets. A row's tiles widen to share what's left over.
const TILE_MIN: f32 = 132.0;

const SEARCH_DEBOUNCE: std::time::Duration = std::time::Duration::from_millis(350);

rox_panel_kit::window_registry!(OpenMatchers, (Option<EntityId>, String));

enum Sink {
    /// Writes the pick into the album's files that have no front cover.
    Commit(Entity<Library>, Album),
    Fill(WeakEntity<CoverEditor>),
}

/// The lookup for the album a local track is on, with no editor behind it.
pub fn open(library: Entity<Library>, now_art: Entity<NowPlayingArt>, key: TrackKey, cx: &mut App) {
    let Some(album) = Album::of(library.read(cx), &key) else {
        return;
    };

    let (artist, title) = (first_name(&album.artist).to_string(), album.title.clone());
    open_with(now_art, Sink::Commit(library, album), artist, title, cx);
}

pub fn open_fill(
    now_art: Entity<NowPlayingArt>,
    editor: WeakEntity<CoverEditor>,
    artist: String,
    album: String,
    cx: &mut App,
) {
    open_with(now_art, Sink::Fill(editor), artist, album, cx);
}

fn open_with(
    now_art: Entity<NowPlayingArt>,
    sink: Sink,
    artist: String,
    album: String,
    cx: &mut App,
) {
    let opener = match &sink {
        Sink::Commit(..) => None,
        Sink::Fill(editor) => Some(editor.entity_id()),
    };
    let key = (opener, format!("{artist}\u{0}{album}"));
    open_or_focus::<OpenMatchers>(
        key,
        move |cx| {
            let bounds = Bounds::centered(None, size(px(DEFAULT_SIZE.0), px(DEFAULT_SIZE.1)), cx);
            rox_panel_api::panel::open_child_window(
                cx,
                || rox_i18n::t!("cover-matcher-window-title"),
                bounds,
                Some(settings_ui::MIN_SIZE),
                move |window, cx| {
                    cx.new(|cx| CoverMatch::new(now_art, sink, artist, album, window, cx))
                },
            )
        },
        cx,
    );
}

struct Loaded {
    candidate: ArtCandidate,
    thumb: Option<Arc<Image>>,
}

struct CoverMatch {
    sink: Sink,
    artist_input: Entity<InputState>,
    album_input: Entity<InputState>,
    search_task: Option<Task<()>>,
    phase: Phase<Loaded>,
    selected: Option<usize>,
    applying: bool,
    error: Option<SharedString>,
    scroll: ScrollHandle,
    now_art: Entity<NowPlayingArt>,
    backdrop: WindowBackdrop,
    _input_events: Vec<Subscription>,
    _backdrop_changed: Subscription,
    _retire_on_drop: Subscription,
}

impl CoverMatch {
    fn new(
        now_art: Entity<NowPlayingArt>,
        sink: Sink,
        artist: String,
        album: String,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let artist_input = cx.new(|cx| {
            InputState::new(window, cx)
                .placeholder_key("head-piece-artist", window, cx)
                .default_value(artist)
        });
        let album_input = cx.new(|cx| {
            InputState::new(window, cx)
                .placeholder_key("head-piece-album", window, cx)
                .default_value(album)
        });
        let _input_events = [&artist_input, &album_input]
            .map(|input| {
                cx.subscribe_in(
                    input,
                    window,
                    |this, _, event: &InputEvent, _, cx| match event {
                        InputEvent::Change => this.search_soon(true, cx),
                        InputEvent::PressEnter { .. } => this.search_soon(false, cx),
                        _ => {}
                    },
                )
            })
            .into_iter()
            .collect::<Vec<_>>();
        let _backdrop_changed = cx.observe(&now_art, |_, _, cx| cx.notify());
        let mut this = CoverMatch {
            sink,
            artist_input,
            album_input,
            search_task: None,
            phase: Phase::Searching,
            selected: None,
            applying: false,
            error: None,
            scroll: ScrollHandle::new(),
            now_art,
            backdrop: WindowBackdrop::default(),
            _input_events,
            _backdrop_changed,
            _retire_on_drop: cx.on_release(|this, cx| this.retire_thumbs(cx)),
        };
        this.search_soon(false, cx);
        this
    }

    fn query(&self, cx: &App) -> TrackQuery {
        TrackQuery {
            artist: self.artist_input.read(cx).value().trim().to_string(),
            title: String::new(),
            album: self.album_input.read(cx).value().trim().to_string(),
            duration_secs: None,
        }
    }

    fn search_soon(&mut self, debounce: bool, cx: &mut Context<Self>) {
        let query = self.query(cx);
        self.retire_thumbs(cx);
        self.phase = Phase::Searching;
        self.selected = None;
        cx.notify();
        self.search_task = Some(cx.spawn(async move |this, cx| {
            if debounce {
                cx.background_executor().timer(SEARCH_DEBOUNCE).await;
            }
            let result = cx
                .background_executor()
                .spawn(async move { providers::search_art(&query) })
                .await;
            this.update(cx, |this, cx| this.fill(result, cx)).ok();
        }));
    }

    /// gpui's asset cache never evicts, so without this every search leaves its covers decoded.
    fn retire_thumbs(&mut self, cx: &mut App) {
        let Phase::Ready(loaded) = &mut self.phase else {
            return;
        };

        for image in loaded.iter_mut().filter_map(|slot| slot.thumb.take()) {
            image.remove_asset(cx);
        }
    }

    fn fill(&mut self, result: Result<Vec<ArtCandidate>, String>, cx: &mut Context<Self>) {
        match result {
            Ok(found) => {
                self.selected = (!found.is_empty()).then_some(0);
                self.phase = Phase::Ready(
                    found
                        .into_iter()
                        .map(|candidate| Loaded {
                            candidate,
                            thumb: None,
                        })
                        .collect(),
                );
                self.load_thumbs(cx);
            }
            Err(e) => {
                log::warn!("cover search: {e}");
                self.phase = Phase::Failed(rox_i18n::t!("cover-matcher-search-failed", error = e));
            }
        }
        cx.notify();
    }

    fn load_thumbs(&self, cx: &mut Context<Self>) {
        let Phase::Ready(loaded) = &self.phase else {
            return;
        };
        for (i, slot) in loaded.iter().enumerate() {
            let url = slot.candidate.thumb_url.clone();
            cx.spawn(async move |this, cx| {
                let fetch = url.clone();
                let bytes = cx
                    .background_executor()
                    .spawn(async move { providers::fetch_image(&fetch) })
                    .await;
                let Ok(bytes) = bytes else { return };
                let Some(mime) = sniff_mime(&bytes) else {
                    return;
                };
                let Some(image) = decode(&bytes, mime) else {
                    return;
                };
                this.update(cx, |this, cx| {
                    if let Phase::Ready(loaded) = &mut this.phase
                        && let Some(slot) = loaded.get_mut(i)
                        && slot.candidate.thumb_url == url
                    {
                        slot.thumb = Some(image);
                        cx.notify();
                    }
                })
                .ok();
            })
            .detach();
        }
    }

    fn apply(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.applying {
            return;
        }
        let Phase::Ready(loaded) = &self.phase else {
            return;
        };
        let Some(url) = self
            .selected
            .and_then(|ix| loaded.get(ix))
            .map(|slot| slot.candidate.full_url.clone())
        else {
            return;
        };
        self.applying = true;
        self.error = None;
        cx.notify();
        cx.spawn_in(window, async move |this, cx| {
            let fetch = url.clone();
            let bytes = cx
                .background_executor()
                .spawn(async move { providers::fetch_image(&fetch) })
                .await;
            this.update_in(cx, |this, window, cx| {
                match bytes.and_then(|bytes| {
                    let mime = sniff_mime(&bytes).ok_or_else(|| {
                        rox_i18n::t!("cover-matcher-unsupported-format").to_string()
                    })?;
                    Ok((bytes, mime.to_string()))
                }) {
                    Ok((bytes, mime)) => this.land(bytes, mime, window, cx),
                    Err(e) => {
                        this.applying = false;
                        this.error = Some(e.into());
                        cx.notify();
                    }
                }
            })
            .ok();
        })
        .detach();
    }

    fn land(&mut self, bytes: Vec<u8>, mime: String, window: &mut Window, cx: &mut Context<Self>) {
        match &self.sink {
            Sink::Fill(editor) => {
                let set = editor
                    .update(cx, |editor, cx| editor.set_front(bytes, mime, cx))
                    .is_ok();
                if set {
                    window.remove_window();
                } else {
                    self.applying = false;
                    self.error = Some(rox_i18n::t!("cover-matcher-editor-closed"));
                    cx.notify();
                }
            }

            Sink::Commit(library, album) => {
                let (library, album) = (library.clone(), album.clone());
                let picture = Arc::new(Picture { bytes, mime });
                cx.spawn_in(window, async move |this, cx| {
                    let given = album_cover::give(&library, album, picture, cx).await;
                    this.update_in(cx, |this, window, cx| match given {
                        Ok(()) => window.remove_window(),

                        Err(e) => {
                            this.applying = false;
                            this.error = Some(e);
                            cx.notify();
                        }
                    })
                    .ok();
                })
                .detach();
            }
        }
    }

    fn search_fields(&self) -> Div {
        let field = |label: SharedString, input: &Entity<InputState>| {
            div()
                .flex_1()
                .min_w_0()
                .flex()
                .flex_col()
                .gap(tokens::SPACE_XS)
                .child(
                    div()
                        .text_xs()
                        .text_color(palette::text_muted())
                        .child(label),
                )
                .child(Input::new(input).small())
        };
        div()
            .flex()
            .flex_row()
            .gap(tokens::SPACE_SM)
            .child(field(rox_i18n::t!("head-piece-artist"), &self.artist_input))
            .child(field(rox_i18n::t!("head-piece-album"), &self.album_input))
    }

    fn grid(&self, loaded: &[Loaded], width: Pixels, cx: &mut Context<Self>) -> Div {
        let tile = tile_side(width);
        let mut grid = div().flex().flex_row().flex_wrap().gap(tokens::SPACE_MD);
        for (ix, slot) in loaded.iter().enumerate() {
            let selected = self.selected == Some(ix);
            let preview = match &slot.thumb {
                Some(image) => div()
                    .size_full()
                    .child(
                        img(image.clone())
                            .size_full()
                            .overflow_hidden()
                            .object_fit(ObjectFit::Cover),
                    )
                    .into_any_element(),
                None => div()
                    .size_full()
                    .flex()
                    .items_center()
                    .justify_center()
                    .text_color(palette::text_faint())
                    .child(gpui::svg().path(icons::IMAGE).size(px(22.)))
                    .into_any_element(),
            };
            let source = rox_i18n::t!(
                "cover-matcher-tile-info",
                provider = slot.candidate.provider,
                width = slot.candidate.width as u64
            );
            grid = grid.child(
                div()
                    .id(("cover", ix))
                    .w(tile)
                    .flex()
                    .flex_col()
                    .gap(tokens::SPACE_XS)
                    .cursor_pointer()
                    .on_click(cx.listener(move |this, _, _, cx| {
                        this.selected = Some(ix);
                        cx.notify();
                    }))
                    .child(
                        div()
                            .w(tile)
                            .h(tile)
                            .rounded(tokens::RADIUS)
                            .border_2()
                            .border_color(if selected {
                                palette::accent()
                            } else {
                                palette::border()
                            })
                            .bg(palette::bg_root())
                            .overflow_hidden()
                            .child(preview),
                    )
                    .when(!slot.candidate.album.is_empty(), |d| {
                        d.child(
                            div()
                                .text_xs()
                                .text_color(palette::text_bright())
                                .truncate()
                                .child(SharedString::from(slot.candidate.album.clone())),
                        )
                    })
                    .child(
                        div()
                            .text_xs()
                            .text_color(palette::text_muted())
                            .truncate()
                            .child(source),
                    ),
            );
        }
        grid
    }

    fn blocker(&self) -> Option<SharedString> {
        if !matches!(self.phase, Phase::Ready(ref l) if !l.is_empty()) {
            return Some(match self.phase {
                Phase::Searching => rox_i18n::t!("cover-matcher-searching"),
                _ => rox_i18n::t!("cover-matcher-blocked-no-cover"),
            });
        }
        if self.selected.is_none() {
            return Some(rox_i18n::t!("cover-matcher-blocked-pick"));
        }
        if self.applying {
            return Some(rox_i18n::t!("cover-matcher-blocked-fetching"));
        }
        None
    }

    fn waiting(&self) -> bool {
        matches!(self.phase, Phase::Searching) || self.applying
    }

    fn footer(&self, can_apply: bool, cx: &mut Context<Self>) -> Div {
        let blocker = self.blocker();
        window_footer()
            .child(match blocker {
                Some(reason) if self.waiting() => div()
                    .text_xs()
                    .text_color(palette::text_muted())
                    .child(rox_panel_api::spin::working(reason)),
                Some(reason) => div()
                    .text_xs()
                    .text_color(palette::tone_warn())
                    .child(reason),
                None => div(),
            })
            .child(
                footer_buttons()
                    .child(settings_ui::small_button(
                        if self.applying {
                            rox_i18n::t!("cover-matcher-setting")
                        } else {
                            rox_i18n::t!("cover-matcher-set-cover")
                        },
                        icons::CHECK,
                        !can_apply,
                        cx.listener(|this, _, window, cx| this.apply(window, cx)),
                    ))
                    .child(settings_ui::small_button(
                        rox_i18n::t!("settings-common-cancel"),
                        icons::CLOSE,
                        self.applying,
                        cx.listener(|_, _, window, _| window.remove_window()),
                    )),
            )
    }
}

/// The side of a tile when a row holds as many as fit in `width` and leaves no room beside them.
fn tile_side(width: Pixels) -> Pixels {
    let gap = tokens::SPACE_MD;
    let lanes = ((width + gap) / (px(TILE_MIN) + gap)).floor().max(1.);

    ((width - gap * (lanes - 1.)) / lanes).floor().max(px(1.))
}

impl Render for CoverMatch {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let can_apply = self.blocker().is_none();
        let count = match &self.phase {
            Phase::Ready(loaded) if !loaded.is_empty() => Some(
                div()
                    .text_xs()
                    .text_color(palette::text())
                    .child(rox_i18n::t!(
                        "cover-matcher-cover-count",
                        count = loaded.len() as u64
                    ))
                    .into_any_element(),
            ),
            _ => None,
        };

        let width = window.viewport_size().width - tokens::SPACE_MD * 2.;
        let content = match &self.phase {
            Phase::Searching => {
                rox_panel_api::spin::wait_face(rox_i18n::t!("cover-matcher-searching"))
                    .into_any_element()
            }
            Phase::Failed(e) => {
                rox_panel_api::openers::console_notice(e.clone()).into_any_element()
            }
            Phase::Ready(loaded) if loaded.is_empty() => {
                note(rox_i18n::t!("cover-matcher-no-covers")).into_any_element()
            }
            Phase::Ready(loaded) => div()
                .id("cover-grid")
                .size_full()
                .overflow_y_scroll()
                .track_scroll(&self.scroll)
                .child(self.grid(loaded, width, cx))
                .into_any_element(),
        };

        div()
            .size_full()
            .flex()
            .flex_col()
            .bg(palette::bg_elevated())
            .text_color(palette::text_bright())
            .text_sm()
            .children(self.backdrop.layer(&self.now_art, window, cx))
            .child(
                div()
                    .flex_1()
                    .min_h_0()
                    .flex()
                    .flex_col()
                    .bg(palette::bg_elevated())
                    .gap(SECTION_GAP)
                    .p(tokens::SPACE_MD)
                    .child(section(
                        rox_i18n::t!("query-search"),
                        None,
                        self.search_fields(),
                    ))
                    .when_some(self.error.clone(), |d, error| {
                        d.child(div().text_color(palette::text_muted()).child(error))
                    })
                    .child(
                        section(
                            rox_i18n::t!("art-covers-section"),
                            count,
                            div().flex_1().min_h_0().child(content),
                        )
                        .flex_1()
                        .min_h_0(),
                    ),
            )
            .child(self.footer(can_apply, cx))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_covers_fill_the_row() {
        for (width, lanes) in [(100., 1.), (696., 4.), (1000., 7.)] {
            let used = tile_side(px(width)) * lanes + tokens::SPACE_MD * (lanes - 1.);

            assert!(
                used <= px(width) && used > px(width - lanes),
                "{lanes} in {width}"
            );
        }
    }
}
