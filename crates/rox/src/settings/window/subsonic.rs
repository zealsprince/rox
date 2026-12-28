//! A server's position in `subsonic` is its account's index in accounts.json.

use std::collections::HashMap;

use super::*;

use gpui::Focusable;
use rox_core::settings::{PluginRecord, SubsonicAccount};
use rox_library::rusqlite;
use rox_panel_kit::PlaceholderKey as _;
use rox_services::sources::{SourceSynced, is_source, source_of};

const SUBSONIC_SYNC_POLL: Duration = Duration::from_millis(500);

pub(super) const KEYWORDS: &[&str] = &[
    "subsonic",
    "opensubsonic",
    "navidrome",
    "airsonic",
    "gonic",
    "server",
    "url",
    "host",
    "address",
    "user",
    "password",
    "login",
    "credentials",
    "connect",
    "test",
    "ping",
    "sync",
    "catalog",
    "refresh",
    "delete",
    "forget",
];

type Write = fn(&mut SubsonicAccount, String);

/// In the order of `SubsonicForm::inputs`.
const WRITES: [Write; 4] = [
    |a, value| a.name = value.trim().to_string(),
    |a, value| a.url = value.trim().to_string(),
    |a, value| a.user = value.trim().to_string(),
    // Stored exactly as typed: a password can end in a space.
    |a, value| a.password = value,
];

/// In the order of `SubsonicForm::inputs`.
const READS: [fn(&SubsonicAccount) -> &str; 4] =
    [|a| &a.name, |a| &a.url, |a| &a.user, |a| &a.password];

pub(crate) struct SubsonicForm {
    id: u64,
    name: Entity<InputState>,
    url: Entity<InputState>,
    user: Entity<InputState>,
    password: Entity<InputState>,
    enabled: bool,
    report_plays: bool,
    sync_at_launch: bool,
    fresh: bool,
    status: Option<SharedString>,
    checked: Option<(String, String, String)>,
    stats: Stats,
    last_sync: i64,
    dirty: bool,
    /// Typed into since the last save.
    typed: bool,
    _changes: Vec<Subscription>,
}

#[derive(Clone, Copy)]
enum Switch {
    ReportPlays,
    SyncAtLaunch,
}

impl SubsonicForm {
    pub(crate) fn new(
        id: u64,
        account: &SubsonicAccount,
        window: &mut Window,
        cx: &mut Context<SettingsWindow>,
    ) -> Self {
        let mut field = |placeholder: &'static str, value: &str, masked: bool| {
            let value = value.to_string();
            cx.new(|cx| {
                InputState::new(window, cx)
                    .placeholder_key(placeholder, window, cx)
                    .masked(masked)
                    .default_value(value)
            })
        };

        let name = field(
            "settings-integrations-subsonic-name-placeholder",
            &account.name,
            false,
        );
        let url = field(
            "settings-integrations-subsonic-url-placeholder",
            &account.url,
            false,
        );
        let user = field(
            "settings-integrations-subsonic-user-placeholder",
            &account.user,
            false,
        );
        let password = field(
            "settings-integrations-subsonic-password-placeholder",
            &account.password,
            true,
        );

        // Whether a change moves the connection, which a name doesn't.
        let fields: [(&Entity<InputState>, bool); 4] = [
            (&name, false),
            (&url, true),
            (&user, true),
            (&password, true),
        ];

        let _changes = fields
            .into_iter()
            .map(|(input, moves)| {
                let on_event =
                    move |this: &mut SettingsWindow,
                          input: Entity<InputState>,
                          event: &InputEvent,
                          cx: &mut Context<SettingsWindow>| {
                        this.subsonic_field_event(id, &input, event, moves, cx)
                    };

                cx.subscribe(input, on_event)
            })
            .collect();

        SubsonicForm {
            id,
            name,
            url,
            user,
            password,
            enabled: account.enabled,
            report_plays: account.report_plays,
            sync_at_launch: account.sync_at_launch,
            fresh: false,
            status: rox_services::sources::sync_failure(account)
                .map(|e| rox_i18n::t!("settings-integrations-subsonic-sync-failed", error = e)),
            checked: None,
            stats: Stats::default(),
            last_sync: account.last_sync,
            dirty: false,
            typed: false,
            _changes,
        }
    }

    fn account(&self, cx: &App) -> SubsonicAccount {
        SubsonicAccount {
            enabled: self.enabled,
            name: self.name.read(cx).value().to_string(),
            url: self.url.read(cx).value().trim().to_string(),
            user: self.user.read(cx).value().trim().to_string(),
            password: self.password.read(cx).value().to_string(),
            last_sync: self.last_sync,
            report_plays: self.report_plays,
            sync_at_launch: self.sync_at_launch,
        }
    }

    fn inputs(&self) -> [&Entity<InputState>; 4] {
        [&self.name, &self.url, &self.user, &self.password]
    }

    /// Whether the fields say what the stored account says, as a save would write them.
    fn holds(&self, stored: &SubsonicAccount, cx: &App) -> bool {
        let mut typed = stored.clone();
        for (write, input) in WRITES.into_iter().zip(self.inputs()) {
            write(&mut typed, input.read(cx).value().to_string());
        }
        typed == *stored
    }

    fn label(&self, cx: &App) -> SharedString {
        let label = self.account(cx).label();
        if label.is_empty() {
            return rox_i18n::t!("settings-integrations-subsonic-new");
        }

        SharedString::from(label)
    }

    fn addressed(&self, cx: &App) -> bool {
        !self.url.read(cx).value().trim().is_empty()
    }
}

impl SettingsWindow {
    pub(super) fn subsonic_rows(&self, cx: &mut Context<Self>) -> Vec<Stateful<Div>> {
        (0..self.subsonic.len())
            .filter(|&ix| !self.subsonic[ix].fresh)
            .map(|ix| self.subsonic_row(ix, cx))
            .collect()
    }

    fn subsonic_row(&self, ix: usize, cx: &mut Context<Self>) -> Stateful<Div> {
        let form = &self.subsonic[ix];
        let id = form.id;
        let stats = form.stats;

        let name = div()
            .id(SharedString::from(format!("subsonic-name-{id}")))
            .flex_1()
            .min_w_0()
            .flex()
            .flex_row()
            .items_center()
            .gap(tokens::SPACE_SM)
            .cursor_pointer()
            .on_click(cx.listener(move |this, _, _, cx| this.open_subsonic(id, cx)))
            .child(
                svg()
                    .path(icons::DATABASE)
                    .size(px(14.))
                    .flex_none()
                    .text_color(palette::text_muted()),
            )
            .child(div().min_w_0().truncate().child(form.label(cx)))
            .child(
                div()
                    .flex_none()
                    .text_xs()
                    .text_color(palette::text_muted())
                    .child(self.subsonic_standing(ix, cx)),
            );

        let actions = div()
            .flex()
            .flex_row()
            .items_center()
            .child(icon_button(
                icons::PENCIL,
                false,
                cx.listener(move |this, _, _, cx| this.open_subsonic(id, cx)),
            ))
            .child(icon_button(
                icons::CLOSE,
                self.subsonic_syncing,
                cx.listener(move |this, _, _, cx| {
                    this.pending = Some(Pending::RemoveSubsonic(id));
                    cx.notify();
                }),
            ));

        div()
            .id(SharedString::from(format!("subsonic-row-{id}")))
            .flex()
            .flex_row()
            .items_center()
            .gap(tokens::SPACE_MD)
            .py(tokens::SPACE_XS)
            .border_b_1()
            .border_color(palette::border())
            .when(!form.enabled, |row| row.text_color(palette::text_muted()))
            .child(name)
            .child(number_cell(TRACKS_COL_W, stats.tracks.to_string()))
            .child(number_cell(ALBUMS_COL_W, stats.albums.to_string()))
            .child(number_cell(SIZE_COL_W, human_size(stats.bytes)))
            .child(action_cell(actions))
    }

    pub(super) fn plugin_rows(&self) -> Vec<Stateful<Div>> {
        library_sources(&self.plugins)
            .map(|(record, stats)| plugin_row(record, *stats))
            .collect()
    }

    fn subsonic_standing(&self, ix: usize, cx: &App) -> SharedString {
        let form = &self.subsonic[ix];

        if !form.enabled {
            return rox_i18n::t!("settings-library-source-off");
        }

        if let Some((done, total)) = self.subsonic_progress(ix, cx) {
            return rox_i18n::t!(
                "settings-integrations-subsonic-syncing",
                done = done as i64,
                total = total as i64
            );
        }

        if form.last_sync == 0 {
            return rox_i18n::t!("settings-integrations-subsonic-sync-never");
        }

        rox_i18n::t!(
            "settings-library-source-synced",
            date = rox_core::fmt::fmt_date(form.last_sync)
        )
    }

    fn subsonic_progress(&self, ix: usize, cx: &App) -> Option<(usize, usize)> {
        let source = rox_services::sources::syncing_source()?;
        let mine = rox_services::sources::source_of(&self.subsonic[ix].account(cx))?;

        (source == mine)
            .then(rox_services::sources::progress)
            .flatten()
    }

    pub(super) fn subsonic_dialog(
        &self,
        _window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Option<impl IntoElement + use<>> {
        let id = self.subsonic_editing?;
        let ix = self.subsonic_index(id)?;
        let form = &self.subsonic[ix];

        let title = match form.fresh {
            true => rox_i18n::t!("settings-library-subsonic-add-title"),
            false => form.label(cx),
        };

        let buttons = div()
            .flex()
            .flex_row()
            .items_center()
            .gap(tokens::SPACE_SM)
            .when(!form.fresh, |d| {
                d.child(dialog_button(
                    rox_i18n::t!("settings-integrations-subsonic-remove"),
                    false,
                    cx.listener(move |this, _, _, cx| {
                        this.pending = Some(Pending::RemoveSubsonic(id));
                        cx.notify();
                    }),
                ))
            })
            .child(div().flex_1())
            .when(form.fresh, |d| {
                let addressed = form.addressed(cx);

                d.child(dialog_button(
                    rox_i18n::t!("settings-common-cancel"),
                    false,
                    cx.listener(move |this, _, _, cx| this.close_subsonic(cx)),
                ))
                .child(
                    div()
                        .when(!addressed, |d| d.opacity(0.5))
                        .child(dialog_button(
                            rox_i18n::t!("settings-common-add"),
                            true,
                            cx.listener(move |this, _, _, cx| this.confirm_subsonic(id, cx)),
                        )),
                )
            })
            .when(!form.fresh, |d| {
                d.child(dialog_button(
                    rox_i18n::t!("settings-common-done"),
                    true,
                    cx.listener(move |this, _, _, cx| this.close_subsonic(cx)),
                ))
            });

        Some(
            div()
                .absolute()
                .inset_0()
                .occlude()
                .flex()
                .items_center()
                .justify_center()
                .on_key_down(cx.listener(|this, event: &gpui::KeyDownEvent, _, cx| {
                    if event.keystroke.key == "escape" {
                        this.close_subsonic(cx);
                        cx.stop_propagation();
                    }
                }))
                .p(tokens::SPACE_MD)
                .bg(gpui::rgba(0x00000066))
                .child(
                    dialog_card(
                        SharedString::from(format!("subsonic-dialog-{id}")),
                        div()
                            .flex()
                            .flex_col()
                            .gap(tokens::SPACE_MD)
                            .child(
                                div()
                                    .flex()
                                    .flex_col()
                                    .gap(tokens::SPACE_XS)
                                    .child(title)
                                    .when(form.fresh, |d| {
                                        d.child(
                                            div()
                                                .text_xs()
                                                .text_color(palette::text_muted())
                                                .child(rox_i18n::t!(
                                                    "settings-library-subsonic-add-note"
                                                )),
                                        )
                                    }),
                            )
                            .child(self.subsonic_fields(ix, cx)),
                        buttons,
                    )
                    .w(px(560.))
                    .bg(palette::bg_root_opaque()),
                ),
        )
    }

    fn subsonic_fields(&self, ix: usize, cx: &mut Context<Self>) -> Div {
        let form = &self.subsonic[ix];
        let id = form.id;

        div()
            .flex()
            .flex_col()
            .gap(tokens::SPACE_SM)
            .when(!form.fresh, |block| {
                block.child(block_row(
                    "settings-integrations-subsonic-use",
                    panel::toggle(
                        form.enabled,
                        move |this: &mut Self, on, cx| this.set_subsonic_enabled(id, on, cx),
                        cx,
                    ),
                ))
            })
            .when(form.enabled, |block| {
                block
                    .child(block_row(
                        "settings-integrations-subsonic-name",
                        Input::new(&form.name).w(px(260.)),
                    ))
                    .child(block_row(
                        "settings-integrations-subsonic-server",
                        Input::new(&form.url).w(px(260.)),
                    ))
                    .child(block_row(
                        "settings-integrations-subsonic-credentials",
                        div()
                            .flex()
                            .flex_row()
                            .items_center()
                            .gap(tokens::SPACE_SM)
                            .child(Input::new(&form.user).w(px(120.)))
                            .child(Input::new(&form.password).mask_toggle().w(px(140.))),
                    ))
                    .child(self.subsonic_connect_row(ix, cx))
                    .when(!form.fresh, |block| {
                        block
                            .child(self.subsonic_sync_row(ix, cx))
                            .child(block_row(
                                "settings-integrations-subsonic-sync-at-launch",
                                panel::toggle(
                                    form.sync_at_launch,
                                    move |this: &mut Self, on, cx| {
                                        this.set_subsonic_switch(id, Switch::SyncAtLaunch, on, cx)
                                    },
                                    cx,
                                ),
                            ))
                            .child(block_row(
                                "settings-integrations-subsonic-report-plays",
                                panel::toggle(
                                    form.report_plays,
                                    move |this: &mut Self, on, cx| {
                                        this.set_subsonic_switch(id, Switch::ReportPlays, on, cx)
                                    },
                                    cx,
                                ),
                            ))
                    })
            })
    }

    fn subsonic_connect_row(&self, ix: usize, cx: &mut Context<Self>) -> Div {
        let form = &self.subsonic[ix];
        let id = form.id;

        let status = form
            .status
            .clone()
            .unwrap_or_else(|| rox_i18n::t!("settings-integrations-scrobble-status-not-connected"));

        panel::setting_row(
            status,
            None,
            small_button(
                rox_i18n::t!("settings-integrations-subsonic-connect"),
                icons::LINK,
                !form.addressed(cx),
                cx.listener(move |this, _, _, cx| this.subsonic_connect(id, cx)),
            ),
        )
    }

    fn subsonic_sync_row(&self, ix: usize, cx: &mut Context<Self>) -> Div {
        let form = &self.subsonic[ix];
        let id = form.id;

        let state: SharedString = match self.subsonic_progress(ix, cx) {
            Some((done, total)) => rox_i18n::t!(
                "settings-integrations-subsonic-syncing",
                done = done as i64,
                total = total as i64
            ),

            None if form.last_sync == 0 => {
                rox_i18n::t!("settings-integrations-subsonic-sync-never")
            }

            None => rox_i18n::t!(
                "settings-integrations-subsonic-sync-count",
                n = form.stats.tracks as i64,
                date = rox_core::fmt::fmt_date(form.last_sync)
            ),
        };

        panel::setting_row(
            state,
            Some(rox_i18n::t!(
                "settings-integrations-subsonic-sync-now.description"
            )),
            small_button(
                rox_i18n::t!("settings-integrations-subsonic-sync-now"),
                icons::REFRESH_CW,
                self.subsonic_syncing || !form.addressed(cx),
                cx.listener(move |this, _, _, cx| this.subsonic_sync(id, cx)),
            ),
        )
    }

    /// Any sync, Sync Now's or the launch's, lands on its server's row here.
    pub(super) fn subsonic_synced(&mut self, synced: &SourceSynced, cx: &mut Context<Self>) {
        let accounts = Settings::load().accounts.subsonic_servers;
        let Some(ix) = accounts
            .iter()
            .position(|account| source_of(account).as_deref() == Some(synced.source.as_str()))
        else {
            return;
        };

        // A window opened mid-sync took its busy flag from that sync, and only this clears it.
        self.subsonic_syncing = rox_services::sources::syncing();

        self.refresh_subsonic_rows(cx);
        self.show_sync_result(ix, synced.error.clone());

        cx.notify();
    }

    fn show_sync_result(&mut self, ix: usize, error: Option<String>) {
        let Some(form) = self.subsonic.get_mut(ix) else {
            return;
        };

        form.status =
            error.map(|e| rox_i18n::t!("settings-integrations-subsonic-sync-failed", error = e));
    }

    pub(super) fn subsonic_label(&self, id: u64, cx: &App) -> SharedString {
        match self.subsonic_index(id) {
            Some(ix) => self.subsonic[ix].label(cx),
            None => rox_i18n::t!("settings-integrations-subsonic-new"),
        }
    }

    fn subsonic_index(&self, id: u64) -> Option<usize> {
        self.subsonic.iter().position(|form| form.id == id)
    }

    fn subsonic_field_event(
        &mut self,
        id: u64,
        _input: &Entity<InputState>,
        event: &InputEvent,
        moves: bool,
        cx: &mut Context<Self>,
    ) {
        match event {
            InputEvent::Change => self.subsonic_typed(id, moves, cx),

            InputEvent::Blur | InputEvent::PressEnter { .. } => {
                self.subsonic_moved(cx);
                self.subsonic_autocheck(id, cx);
                self.field_left(cx);
            }

            InputEvent::Focus => {}
        }
    }

    fn subsonic_typed(&mut self, id: u64, moves: bool, cx: &mut Context<Self>) {
        let Some(ix) = self.subsonic_index(id) else {
            return;
        };

        // A follow from the file lands the stored account, which isn't typed.
        let stored = Settings::load().accounts.subsonic_servers.get(ix).cloned();
        if stored.is_some_and(|stored| self.subsonic[ix].holds(&stored, cx)) {
            return;
        }

        let form = &mut self.subsonic[ix];
        form.typed = true;
        form.dirty = true;
        if moves {
            form.status = None;
        }

        cx.notify();
    }

    /// Forms not typed into since their last save take the stored account. The focused field
    /// waits for focus to leave it.
    pub(super) fn follow_subsonic(
        &mut self,
        saved: &Settings,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        for (form, stored) in self.subsonic.iter().zip(&saved.accounts.subsonic_servers) {
            if form.typed {
                continue;
            }

            for (input, read) in form.inputs().into_iter().zip(READS) {
                let state = input.read(cx);
                let value = read(stored);
                if state.value().as_ref() == value || state.focus_handle(cx).is_focused(window) {
                    continue;
                }

                let value = value.to_string();
                input.update(cx, |input, cx| input.set_value(value, window, cx));
            }
        }
    }

    /// Writes what the typed-into forms hold. Anything that reads the saved accounts, a ping or
    /// a sync, saves first, since a click on its button leaves the field focused.
    fn subsonic_save(&mut self, cx: &App) {
        let mut typed: Vec<(usize, [String; 4])> = Vec::new();
        for (ix, form) in self.subsonic.iter_mut().enumerate() {
            if std::mem::take(&mut form.typed) {
                let values = form
                    .inputs()
                    .map(|input| input.read(cx).value().to_string());
                typed.push((ix, values));
            }
        }
        if typed.is_empty() {
            return;
        }

        Settings::update(move |s| {
            for (ix, values) in typed {
                let Some(account) = s.accounts.subsonic_servers.get_mut(ix) else {
                    continue;
                };

                for (write, value) in WRITES.into_iter().zip(values) {
                    write(account, value);
                }
            }
        });
    }

    pub(super) fn add_subsonic(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let account = SubsonicAccount {
            enabled: true,
            ..SubsonicAccount::default()
        };

        let stored = account.clone();
        Settings::update(move |s| s.accounts.subsonic_servers.push(stored));

        let id = self.subsonic_next_id;
        self.subsonic_next_id += 1;

        let mut form = SubsonicForm::new(id, &account, window, cx);
        form.fresh = true;
        window.focus(&form.url.read(cx).focus_handle(cx));

        self.subsonic.push(form);
        self.subsonic_editing = Some(id);
        self.source_stats_owed = true;
        self.read_source_stats_if_shown(cx);

        cx.notify();
    }

    fn open_subsonic(&mut self, id: u64, cx: &mut Context<Self>) {
        self.subsonic_editing = Some(id);
        cx.notify();
    }

    fn close_subsonic(&mut self, cx: &mut Context<Self>) {
        let Some(id) = self.subsonic_editing.take() else {
            return;
        };

        match self.subsonic_index(id) {
            Some(ix) if self.subsonic[ix].fresh && rox_services::sources::syncing() => {
                self.subsonic[ix].fresh = false;
            }

            Some(ix) if self.subsonic[ix].fresh => self.remove_subsonic(id, cx),

            Some(_) => self.subsonic_moved(cx),

            None => {}
        }

        cx.notify();
    }

    fn confirm_subsonic(&mut self, id: u64, cx: &mut Context<Self>) {
        let Some(ix) = self.subsonic_index(id) else {
            return;
        };

        if !self.subsonic[ix].addressed(cx) {
            return;
        }

        self.subsonic[ix].fresh = false;
        self.subsonic_editing = None;
        self.subsonic_moved(cx);
        self.subsonic_sync(id, cx);

        cx.notify();
    }

    pub(super) fn remove_subsonic(&mut self, id: u64, cx: &mut Context<Self>) {
        if rox_services::sources::syncing() {
            return;
        }

        self.subsonic_save(cx);

        let Some(ix) = self.subsonic_index(id) else {
            return;
        };

        let pass = rox_services::sources::remove(ix, self.library.clone(), cx);
        self.subsonic.remove(ix);

        if self.subsonic_editing == Some(id) {
            self.subsonic_editing = None;
        }

        let this = cx.weak_entity();
        self.subsonic_follow = Some(follow(this, pass, cx));

        cx.notify();
    }

    fn set_subsonic_enabled(&mut self, id: u64, on: bool, cx: &mut Context<Self>) {
        let Some(ix) = self.subsonic_index(id) else {
            return;
        };

        self.subsonic_save(cx);

        self.subsonic[ix].enabled = on;
        Settings::update(move |s| {
            if let Some(account) = s.accounts.subsonic_servers.get_mut(ix) {
                account.enabled = on;
            }
        });

        rox_services::sources::install_registry();

        let pass = rox_services::sources::follow_accounts(self.library.clone(), cx);
        let this = cx.weak_entity();
        self.subsonic_follow = Some(follow(this, pass, cx));

        cx.notify();
    }

    fn set_subsonic_switch(&mut self, id: u64, switch: Switch, on: bool, cx: &mut Context<Self>) {
        let Some(ix) = self.subsonic_index(id) else {
            return;
        };

        let form = &mut self.subsonic[ix];
        match switch {
            Switch::ReportPlays => form.report_plays = on,
            Switch::SyncAtLaunch => form.sync_at_launch = on,
        }

        Settings::update(move |s| {
            let Some(account) = s.accounts.subsonic_servers.get_mut(ix) else {
                return;
            };

            match switch {
                Switch::ReportPlays => account.report_plays = on,
                Switch::SyncAtLaunch => account.sync_at_launch = on,
            }
        });

        cx.notify();
    }

    /// On blur: mid-edit, each keystroke is its own source id and would drop the catalog.
    fn subsonic_moved(&mut self, cx: &mut Context<Self>) {
        let this = cx.weak_entity();
        if let Some(task) = self.subsonic_commit(this, cx) {
            self.subsonic_follow = Some(task);
        }
    }

    pub(super) fn subsonic_commit(
        &mut self,
        this: WeakEntity<Self>,
        cx: &mut App,
    ) -> Option<Task<()>> {
        self.subsonic_save(cx);
        if !self.subsonic.iter().any(|form| form.dirty) {
            return None;
        }

        for form in &mut self.subsonic {
            form.dirty = false;
        }

        rox_services::sources::install_registry();

        let pass = rox_services::sources::follow_accounts(self.library.clone(), cx);

        Some(follow(this, pass, cx))
    }

    fn refresh_subsonic_rows(&mut self, cx: &mut Context<Self>) {
        let accounts = Settings::load().accounts.subsonic_servers;

        for (form, account) in self.subsonic.iter_mut().zip(&accounts) {
            form.last_sync = account.last_sync;
        }
        self.source_stats_owed = true;
        self.read_source_stats_if_shown(cx);
    }

    /// The library page's per-source counts, read when the page shows and something owes them.
    pub(super) fn read_source_stats_if_shown(&mut self, cx: &mut Context<Self>) {
        if !self.shows(Page::Library, cx) || !self.source_stats_owed {
            return;
        }

        // Refused while the library opens, and its landing owes the read again.
        self.source_stats_owed = false;
        let servers: Vec<Option<String>> = Settings::load()
            .accounts
            .subsonic_servers
            .iter()
            .map(source_of)
            .collect();
        let plugins: Vec<(String, String)> = library_sources(&self.plugins)
            .map(|(record, _)| {
                let source = rox_services::sources::plugin_source(record);
                (record.id.clone(), source)
            })
            .collect();

        let library = self.library.clone();
        self.source_stats_read.read(
            &library,
            "settings sources",
            cx,
            |this| &mut this.source_stats_read,
            move |conn| {
                let stats = |source: &str| rox_library::store::stats_for_source(conn, source);
                let servers = servers
                    .iter()
                    .map(|source| source.as_deref().map_or(Ok(Stats::default()), stats))
                    .collect::<rusqlite::Result<Vec<_>>>()?;
                let plugins = plugins
                    .into_iter()
                    .map(|(id, source)| Ok((id, stats(&source)?)))
                    .collect::<rusqlite::Result<HashMap<_, _>>>()?;

                Ok((servers, plugins))
            },
            |this, (servers, plugins), _| {
                // A row added or removed since the read owes another, which lands its own counts.
                if servers.len() == this.subsonic.len() {
                    for (form, stats) in this.subsonic.iter_mut().zip(servers) {
                        form.stats = stats;
                    }
                }

                for (record, held) in &mut this.plugins {
                    if let Some(&stats) = plugins.get(&record.id).filter(|_| is_source(record)) {
                        *held = stats;
                    }
                }
            },
        );
    }

    fn subsonic_autocheck(&mut self, id: u64, cx: &mut Context<Self>) {
        let Some(ix) = self.subsonic_index(id) else {
            return;
        };
        let form = &self.subsonic[ix];
        let read = |input: &Entity<InputState>| input.read(cx).value().trim().to_string();
        let asked = (read(&form.url), read(&form.user), read(&form.password));
        if asked.0.is_empty() || asked.1.is_empty() || asked.2.is_empty() {
            return;
        }
        if form.checked.as_ref() == Some(&asked) {
            return;
        }

        self.subsonic_connect(id, cx);
    }

    fn subsonic_connect(&mut self, id: u64, cx: &mut Context<Self>) {
        let Some(ix) = self.subsonic_index(id) else {
            return;
        };

        self.subsonic_save(cx);

        let read = |input: &Entity<InputState>| input.read(cx).value().trim().to_string();
        let form = &self.subsonic[ix];
        let asked = (read(&form.url), read(&form.user), read(&form.password));
        self.subsonic[ix].checked = Some(asked);
        self.subsonic[ix].status = Some(rox_i18n::t!(
            "settings-integrations-subsonic-status-checking"
        ));

        let ping = rox_services::sources::ping(ix, cx);

        cx.spawn(async move |this, cx| {
            let answer = ping.await;

            this.update(cx, |this, cx| {
                let Some(ix) = this.subsonic_index(id) else {
                    return;
                };

                this.subsonic[ix].status = Some(match answer {
                    Ok(info) if info.server_type.is_empty() => rox_i18n::t!(
                        "settings-integrations-subsonic-status-ok",
                        server = info.version
                    ),

                    Ok(info) => rox_i18n::t!(
                        "settings-integrations-subsonic-status-ok",
                        server = format!("{} {}", info.server_type, info.server_version)
                    ),

                    Err(e) => {
                        rox_i18n::t!("settings-integrations-subsonic-status-failed", error = e)
                    }
                });
                cx.notify();
            })
            .ok();
        })
        .detach();

        cx.notify();
    }

    fn subsonic_sync(&mut self, id: u64, cx: &mut Context<Self>) {
        if self.subsonic_syncing {
            return;
        }

        let Some(ix) = self.subsonic_index(id) else {
            return;
        };

        self.subsonic_save(cx);
        self.subsonic_syncing = true;
        self.subsonic[ix].status = None;

        let sync = rox_services::sources::sync(ix, self.library.clone(), cx);

        cx.spawn(async move |this, cx| {
            let outcome = sync.await;

            this.update(cx, |this, cx| {
                this.subsonic_syncing = false;
                this.refresh_subsonic_rows(cx);

                // A sync that never started has no event behind it, so its error lands here.
                if let (Err(e), Some(ix)) = (outcome, this.subsonic_index(id)) {
                    this.show_sync_result(ix, Some(e));
                }

                cx.notify();
            })
            .ok();
        })
        .detach();

        cx.spawn(async move |this, cx| {
            while rox_services::sources::syncing() {
                cx.background_executor().timer(SUBSONIC_SYNC_POLL).await;

                if this.update(cx, |_, cx| cx.notify()).is_err() {
                    return;
                }
            }
        })
        .detach();

        cx.notify();
    }
}

fn follow(this: WeakEntity<SettingsWindow>, pass: Task<usize>, cx: &mut App) -> Task<()> {
    cx.spawn(async move |cx| {
        pass.await;

        this.update(cx, |this, cx| {
            this.refresh_subsonic_rows(cx);
            cx.notify();
        })
        .ok();
    })
}

fn plugin_row(record: &PluginRecord, stats: Stats) -> Stateful<Div> {
    let label = match record.label.is_empty() {
        true => record.id.clone(),
        false => record.label.clone(),
    };

    let standing = match record.enabled {
        true => rox_i18n::t!("settings-library-source-on"),
        false => rox_i18n::t!("settings-library-source-off"),
    };

    let name = div()
        .flex_1()
        .min_w_0()
        .flex()
        .flex_row()
        .items_center()
        .gap(tokens::SPACE_SM)
        .child(
            svg()
                .path(icons::PLUG)
                .size(px(14.))
                .flex_none()
                .text_color(palette::text_muted()),
        )
        .child(div().min_w_0().truncate().child(label))
        .child(
            div()
                .flex_none()
                .text_xs()
                .text_color(palette::text_muted())
                .child(standing),
        );

    div()
        .id(SharedString::from(format!("plugin-row-{}", record.id)))
        .flex()
        .flex_row()
        .items_center()
        .gap(tokens::SPACE_MD)
        .py(tokens::SPACE_XS)
        .border_b_1()
        .border_color(palette::border())
        .when(!record.enabled, |row| row.text_color(palette::text_muted()))
        .child(name)
        .child(number_cell(TRACKS_COL_W, stats.tracks.to_string()))
        .child(number_cell(ALBUMS_COL_W, stats.albums.to_string()))
        .child(number_cell(SIZE_COL_W, human_size(stats.bytes)))
        .child(div().w(ACTION_COL_W).flex_none())
}

/// The records the library page lists as sources. `plugins` holds the renderers' records too.
fn library_sources(
    plugins: &[(PluginRecord, Stats)],
) -> impl Iterator<Item = &(PluginRecord, Stats)> {
    plugins.iter().filter(|(record, _)| is_source(record))
}

/// A plugin already listed keeps its counts until `read_source_stats_if_shown` lands new ones, so
/// a refresh doesn't show zeros for a frame. A new one starts at zero.
pub(super) fn read_plugins(
    records: &[PluginRecord],
    held: &[(PluginRecord, Stats)],
) -> Vec<(PluginRecord, Stats)> {
    records
        .iter()
        .map(|record| {
            let stats = held
                .iter()
                .find(|(known, _)| known.id == record.id)
                .map(|&(_, stats)| stats)
                .unwrap_or_default();

            (record.clone(), stats)
        })
        .collect()
}

fn block_row(key: &'static str, control: impl IntoElement + 'static) -> Div {
    panel::setting_row(
        rox_i18n::t!(key),
        rox_i18n::try_translate(&format!("{key}.description")),
        control,
    )
}

#[cfg(test)]
mod tests {
    use rox_plugins::Kind;

    use super::*;

    fn record(id: &str, kind: Kind) -> (PluginRecord, Stats) {
        let record = PluginRecord {
            id: id.into(),
            kind,
            enabled: true,
            ..PluginRecord::default()
        };

        (record, Stats::default())
    }

    #[test]
    fn a_renderer_never_gets_a_source_row() {
        let plugins = [
            record("ember", Kind::Renderer),
            record("tones", Kind::Plugin),
            record("tones", Kind::Renderer),
        ];

        let listed: Vec<(&str, Kind)> = library_sources(&plugins)
            .map(|(record, _)| (record.id.as_str(), record.kind))
            .collect();

        assert_eq!(listed, [("tones", Kind::Plugin)]);
    }
}
