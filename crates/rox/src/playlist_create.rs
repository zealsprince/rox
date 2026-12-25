use gpui::{
    App, Bounds, Context, Div, Entity, FocusHandle, Focusable, KeyBinding, Subscription, Window,
    actions, div, prelude::*, px, size,
};
use gpui_component::Icon;
use gpui_component::input::{Input, InputEvent, InputState};
use gpui_component::menu::{DropdownMenu as _, PopupMenuItem};

use rox_design::assets::icons;
use rox_design::{palette, tokens};
use rox_library::playlist_folders::Item;
use rox_panel_api::panel::AppState;
use rox_panel_kit::PlaceholderKey as _;
use rox_panel_kit::ui::{Seg, kbd_line, section, select_field, small_button};
use rox_services::backdrop::WindowBackdrop;

actions!(playlist_create, [Save]);

const CONTEXT: &str = "PlaylistName";

pub fn bindings() -> Vec<KeyBinding> {
    vec![KeyBinding::new("enter", Save, Some(CONTEXT))]
}

enum Action {
    /// A playlist holding `ids`, made in `folder`.
    Create {
        ids: Vec<i64>,
        folder: Option<i64>,
    },
    Rename(i64),
    /// A folder made in `parent`, which then takes in `item`.
    CreateFolder {
        parent: Option<i64>,
        item: Option<Item>,
    },
    RenameFolder(i64),
}

impl Action {
    fn title(&self) -> &'static str {
        match self {
            Action::Create { .. } => "playlist-create-title",
            Action::Rename(_) => "playlist-create-rename-title",
            Action::CreateFolder { .. } => "playlist-create-folder-title",
            Action::RenameFolder(_) => "playlist-create-folder-rename-title",
        }
    }

    fn names_folder(&self) -> bool {
        matches!(self, Action::CreateFolder { .. } | Action::RenameFolder(_))
    }

    /// The folder the new thing goes in.
    fn folder(&self) -> Option<i64> {
        match self {
            Action::Create { folder, .. } => *folder,
            Action::CreateFolder { parent, .. } => *parent,
            Action::Rename(_) | Action::RenameFolder(_) => None,
        }
    }
}

pub fn open(state: AppState, ids: Vec<i64>, cx: &mut App) {
    let services = services(&state, &ids, cx);
    let action = Action::Create { ids, folder: None };
    open_modal(state, action, String::new(), services, cx);
}

pub fn open_in(state: AppState, folder: Option<i64>, cx: &mut App) {
    let ids = Vec::new();
    let services = services(&state, &ids, cx);
    let action = Action::Create { ids, folder };
    open_modal(state, action, String::new(), services, cx);
}

pub fn open_folder(state: AppState, parent: Option<i64>, item: Option<Item>, cx: &mut App) {
    let action = Action::CreateFolder { parent, item };
    open_modal(state, action, String::new(), Vec::new(), cx);
}

pub fn open_folder_rename(state: AppState, id: i64, current: String, cx: &mut App) {
    open_modal(state, Action::RenameFolder(id), current, Vec::new(), cx);
}

/// The plugins that can make a playlist on their service holding these tracks: one only takes
/// its own source's tracks.
fn services(state: &AppState, ids: &[i64], cx: &App) -> Vec<(String, String)> {
    let keys = state.library.read(cx).keys_for(ids).unwrap_or_default();
    if keys.len() != ids.len() {
        return Vec::new();
    }

    rox_services::plugin_playlists::creators()
        .into_iter()
        .filter(|(source, _)| keys.iter().all(|key| &*key.source == source.as_str()))
        .collect()
}

pub fn open_rename(state: AppState, id: i64, current: String, cx: &mut App) {
    open_modal(state, Action::Rename(id), current, Vec::new(), cx);
}

fn open_modal(
    state: AppState,
    action: Action,
    current: String,
    services: Vec<(String, String)>,
    cx: &mut App,
) {
    let verb = action.title();
    let folder = action
        .folder()
        .map(|id| state.library.read(cx).playlist_folders().path(id))
        .filter(|path| !path.is_empty());
    let title = move || {
        rox_i18n::t!(
            "playlist-create-window-title",
            verb = rox_i18n::t!(verb).to_string()
        )
    };
    let mut height = if services.is_empty() { 170. } else { 230. };
    if folder.is_some() {
        height += 24.;
    }
    let bounds = Bounds::centered(None, size(px(380.), px(height)), cx);
    rox_panel_api::panel::open_child_window(cx, title, bounds, None, move |window, cx| {
        cx.new(|cx| PlaylistNameWindow::new(state, action, folder, current, services, window, cx))
    });
}

struct PlaylistNameWindow {
    state: AppState,
    action: Action,
    /// The path of the folder it goes in.
    folder: Option<String>,
    input: Entity<InputState>,
    /// Running plugins that can make it on their service, as `(source, label)`.
    services: Vec<(String, String)>,
    /// The service it's made on, `None` for one of rox's own.
    service: Option<usize>,
    backdrop: WindowBackdrop,
    _input_events: Subscription,
    _backdrop_changed: Subscription,
}

impl PlaylistNameWindow {
    fn new(
        state: AppState,
        action: Action,
        folder: Option<String>,
        current: String,
        services: Vec<(String, String)>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let placeholder = match action.names_folder() {
            true => "playlist-create-folder-placeholder",
            false => "playlist-create-placeholder",
        };
        let input = cx.new(|cx| {
            InputState::new(window, cx)
                .placeholder_key(placeholder, window, cx)
                .default_value(current)
        });
        let _input_events = cx.subscribe_in(&input, window, |_, _, event: &InputEvent, _, cx| {
            if let InputEvent::Change = event {
                cx.notify();
            }
        });
        let _backdrop_changed = cx.observe(&state.now_art, |_, _, cx| cx.notify());
        window.focus(&input.read(cx).focus_handle(cx));
        PlaylistNameWindow {
            state,
            action,
            folder,
            input,
            services,
            service: None,
            backdrop: WindowBackdrop::default(),
            _input_events,
            _backdrop_changed,
        }
    }

    fn savable(&self, cx: &App) -> bool {
        !self.input.read(cx).value().trim().is_empty()
    }

    fn commit(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let name = self.input.read(cx).value().trim().to_string();
        if name.is_empty() {
            return;
        }
        let service = self.service.and_then(|i| self.services.get(i)).cloned();
        self.state
            .library
            .update(cx, |library, cx| match &self.action {
                Action::Create { ids, folder } => {
                    let made = match &service {
                        Some((source, _)) => library.create_mirror(source, &name, ids, cx),
                        None => library.create_playlist(&name, cx),
                    };
                    let Some(id) = made else { return };

                    library.file_new_playlist(id, *folder, cx);
                    if service.is_none() && !ids.is_empty() {
                        library.add_to_playlist(id, ids, cx);
                    }
                }

                Action::Rename(id) => library.rename_playlist(*id, &name, cx),

                Action::CreateFolder { parent, item } => {
                    let made = library.create_playlist_folder(&name, *parent, cx);
                    if let (Some(id), Some(item)) = (made, *item) {
                        library.file_playlist_item(item, Some(id), cx);
                    }
                }

                Action::RenameFolder(id) => library.rename_playlist_folder(*id, &name, cx),
            });
        window.remove_window();
    }

    fn label(&self, service: Option<usize>) -> gpui::SharedString {
        match service.and_then(|i| self.services.get(i)) {
            Some((_, label)) => rox_i18n::t!("playlist-create-on-service", service = label.clone()),
            None => rox_i18n::t!("playlist-create-in-rox"),
        }
    }

    fn glyph(&self, service: Option<usize>) -> gpui::SharedString {
        let icon = service
            .and_then(|i| self.services.get(i))
            .and_then(|(source, _)| rox_services::plugins::icon(source));

        match (service, icon) {
            (None, _) => icons::LIST_MUSIC.into(),
            (Some(_), Some(icon)) => icon,
            (Some(_), None) => icons::PLUG.into(),
        }
    }

    fn where_picker(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let host = cx.entity().downgrade();
        let current = self.service;
        let choices: Vec<(Option<usize>, gpui::SharedString, gpui::SharedString)> =
            std::iter::once(None)
                .chain((0..self.services.len()).map(Some))
                .map(|choice| (choice, self.label(choice), self.glyph(choice)))
                .collect();

        select_field("playlist-create-where", self.label(current), false)
            .glyph(Some(self.glyph(current)))
            .dropdown_menu(move |mut menu, _, _| {
                for (choice, label, glyph) in &choices {
                    let host = host.clone();
                    let choice = *choice;
                    menu = menu.item(
                        PopupMenuItem::new(label.clone())
                            .icon(Icon::default().path(glyph.clone()))
                            .checked(choice == current)
                            .on_click(move |_, _, cx| {
                                if let Some(host) = host.upgrade() {
                                    host.update(cx, |this, cx| {
                                        this.service = choice;
                                        cx.notify();
                                    });
                                }
                            }),
                    );
                }
                menu
            })
    }

    fn footer(&self, savable: bool, cx: &mut Context<Self>) -> Div {
        let hint = if savable {
            kbd_line([
                Seg::Text(rox_i18n::t!("hint-press")),
                Seg::Key(rox_i18n::t!("hint-key-enter")),
                Seg::Text(rox_i18n::t!("hint-to-save")),
            ])
            .text_xs()
            .into_any_element()
        } else {
            div()
                .text_xs()
                .text_color(palette::tone_warn())
                .child(match self.action.names_folder() {
                    true => rox_i18n::t!("playlist-create-folder-not-savable"),
                    false => rox_i18n::t!("playlist-create-not-savable"),
                })
                .into_any_element()
        };
        div()
            .flex()
            .flex_row()
            .items_center()
            .justify_between()
            .gap(tokens::SPACE_SM)
            .px(tokens::SPACE_MD)
            .py(tokens::SPACE_SM)
            .border_t_1()
            .border_color(palette::border())
            .bg(palette::bg_panel())
            .child(hint)
            .child(
                div()
                    .flex()
                    .flex_row()
                    .items_center()
                    .gap(tokens::SPACE_SM)
                    .child(small_button(
                        rox_i18n::t!("dialog-save"),
                        icons::CHECK,
                        !savable,
                        cx.listener(|this, _, window, cx| this.commit(window, cx)),
                    ))
                    .child(small_button(
                        rox_i18n::t!("settings-common-cancel"),
                        icons::CLOSE,
                        false,
                        cx.listener(|_, _, window, _| window.remove_window()),
                    )),
            )
    }
}

impl Focusable for PlaylistNameWindow {
    fn focus_handle(&self, cx: &App) -> FocusHandle {
        self.input.read(cx).focus_handle(cx)
    }
}

impl Render for PlaylistNameWindow {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let savable = self.savable(cx);
        div()
            .size_full()
            .flex()
            .flex_col()
            .key_context(CONTEXT)
            .on_action(cx.listener(|this, _: &Save, window, cx| this.commit(window, cx)))
            .bg(palette::bg_elevated())
            .text_color(palette::text_bright())
            .text_sm()
            .children(self.backdrop.layer(&self.state.now_art, window, cx))
            .child(
                div()
                    .flex_1()
                    .min_h_0()
                    .p(tokens::SPACE_MD)
                    .bg(palette::bg_elevated())
                    .flex()
                    .flex_col()
                    .gap(tokens::SPACE_SM)
                    .child(section(
                        rox_i18n::t!("panel-rename-name"),
                        None,
                        Input::new(&self.input).w_full(),
                    ))
                    .children(self.folder.clone().map(|folder| {
                        div()
                            .text_xs()
                            .truncate()
                            .text_color(palette::text_muted())
                            .child(rox_i18n::t!("playlist-create-in-folder", folder = folder))
                    }))
                    .when(!self.services.is_empty(), |body| {
                        body.child(section(
                            rox_i18n::t!("playlist-create-where"),
                            None,
                            self.where_picker(cx),
                        ))
                    }),
            )
            .child(self.footer(savable, cx))
    }
}
