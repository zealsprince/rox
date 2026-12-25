//! Only [`EnableCard::accept`] approves, and only a Switch On press calls it.

use std::cell::Cell;
use std::rc::Rc;

use gpui::{
    AnyElement, App, Div, EntityId, FontWeight, Rgba, SharedString, Window, div, prelude::*, px,
    svg,
};
use rox_core::settings::{PluginRecord, Settings};
use rox_design::assets::icons;
use rox_design::{palette, tokens};
use rox_panel_kit::ui as settings_ui;
use rox_plugins::manifest::{Entry, Manifest, ProviderDomain};
use rox_plugins::sandbox::{Folder, Tier, Unavailable};
use rox_plugins::shown::{DESCRIPTION_MAX, NAME_MAX, VERSION_MAX, plain};
use rox_plugins::{Kind, Loaded};
use rox_services::plugins::{self as host, Change, Grant, Since};

use crate::package_card;

pub(crate) const WIDTH: f32 = 560.;

const HOSTS_OPEN: usize = 5;

pub(crate) struct EnableCard {
    pub(crate) name: String,
    /// Its hash is what gets approved, not whatever is on disk when Switch On is pressed.
    folder: Loaded,
    manifest: Manifest,
    since: Option<Since>,
    dropped: Vec<Grant>,
    had: Vec<Grant>,
    tier: Option<Tier>,
    approved_tier: Option<String>,
    open: Rc<Open>,
}

#[derive(Default)]
struct Open {
    signals: Cell<bool>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Tone {
    Calm,
    Caution,
    Strong,
}

impl Tone {
    pub(crate) fn icon(self) -> &'static str {
        match self {
            Tone::Calm => icons::LOCK,
            Tone::Caution => icons::LOCK_OPEN,
            Tone::Strong => icons::SHIELD_OFF,
        }
    }

    pub(crate) fn color(self) -> Rgba {
        match self {
            Tone::Calm => palette::tone_good(),
            Tone::Caution | Tone::Strong => palette::tone_warn(),
        }
    }
}

pub(crate) fn no_sandbox(why: &Unavailable, renderer: bool) -> SharedString {
    match why {
        Unavailable::Platform if renderer => rox_i18n::t!("settings-plugins-card-host"),
        Unavailable::Platform => rox_i18n::t!("settings-plugins-card-host-plugin"),
        Unavailable::NoLandlock => rox_i18n::t!("settings-plugins-card-no-sandbox-kernel"),
        Unavailable::LandlockOff => rox_i18n::t!("settings-plugins-card-no-sandbox-off"),
        Unavailable::NoSeccomp => rox_i18n::t!("settings-plugins-card-no-sandbox-seccomp"),
        Unavailable::Failed(error) => rox_i18n::t!(
            "settings-plugins-card-no-sandbox-failed",
            error = error.as_str()
        ),
        Unavailable::NoPermissions => {
            rox_i18n::t!("settings-plugins-card-no-sandbox-permissions-windows")
        }
        Unavailable::NetworkDrive => {
            rox_i18n::t!("settings-plugins-card-no-sandbox-network-drive-windows")
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Mark {
    New,
    Removed,
    Changed,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Part {
    Head,
    Why,
    Authors,
    Runs,
    Sections,
}

pub(crate) const ORDER: [Part; 5] = [
    Part::Head,
    Part::Why,
    Part::Authors,
    Part::Runs,
    Part::Sections,
];

pub(crate) struct Model {
    pub(crate) title: SharedString,
    pub(crate) name: SharedString,
    pub(crate) renderer: bool,
    pub(crate) kind: SharedString,
    pub(crate) byline: SharedString,
    pub(crate) purpose: Option<SharedString>,
    pub(crate) why: Vec<Item>,
    pub(crate) description: Option<SharedString>,
    pub(crate) runs: Runs,
    pub(crate) sections: Vec<Section>,
}

pub(crate) struct Item {
    pub(crate) mark: Option<Mark>,
    pub(crate) text: SharedString,
}

pub(crate) struct Runs {
    pub(crate) tone: Tone,
    pub(crate) lines: Vec<SharedString>,
    pub(crate) asks: Option<Section>,
    pub(crate) gaps: Option<Section>,
}

pub(crate) struct Section {
    pub(crate) heading: SharedString,
    pub(crate) rows: Vec<Row>,
}

pub(crate) struct Row {
    pub(crate) icon: &'static str,

    #[cfg_attr(not(test), expect(dead_code))]
    pub(crate) grant: Option<Grant>,
    pub(crate) text: SharedString,
    pub(crate) note: Option<SharedString>,
    pub(crate) detail: Option<Detail>,
    pub(crate) sends: Option<SharedString>,
}

pub(crate) struct Detail {
    pub(crate) summary: SharedString,
    pub(crate) lines: Vec<SharedString>,
}

impl Row {
    fn new(icon: &'static str, text: SharedString, note: Option<SharedString>) -> Row {
        Row {
            icon,
            grant: None,
            text,
            note,
            detail: None,
            sends: None,
        }
    }
}

impl Section {
    fn of(heading: SharedString, rows: Vec<Row>) -> Option<Section> {
        (!rows.is_empty()).then_some(Section { heading, rows })
    }
}

impl EnableCard {
    pub(crate) fn of(folder: Loaded, record: Option<&PluginRecord>) -> Option<EnableCard> {
        let tier = rox_services::renderers::package_tier(&folder);

        EnableCard::with_tier(folder, record, tier)
    }

    pub(crate) fn with_tier(
        folder: Loaded,
        record: Option<&PluginRecord>,
        tier: Option<Tier>,
    ) -> Option<EnableCard> {
        let manifest = folder.manifest.clone()?;

        let approved = record
            .map(|record| &record.approved_manifest)
            .filter(|approved| !approved.is_null());
        let since = approved.map(|approved| {
            host::since(
                approved,
                record.map(|r| r.hash.as_str()).unwrap_or_default(),
                &folder.document,
                &folder.hash,
            )
        });
        let (dropped, had) = match approved {
            Some(approved) => (
                host::dropped(approved, &folder.document),
                host::grants_in(approved),
            ),
            _ => (Vec::new(), Vec::new()),
        };

        let approved_tier = record
            .map(|record| record.sandbox.clone())
            .filter(|sandbox| !sandbox.is_empty());

        Some(EnableCard {
            name: manifest.name.clone(),
            folder,
            manifest,
            since,
            dropped,
            had,
            tier,
            approved_tier,
            open: Rc::default(),
        })
    }

    pub(crate) fn for_renderer(id: &str) -> Option<EnableCard> {
        EnableCard::for_package(Kind::Renderer, id)
    }

    /// The record must be the folder's kind, or another kind's approval would read as agreed to.
    pub(crate) fn for_package(kind: Kind, id: &str) -> Option<EnableCard> {
        let folder = host::loaded()
            .into_iter()
            .find(|folder| folder.is(kind, id) && folder.runs())?;
        let records = Settings::load().accounts.plugins;
        let record = records.iter().find(|record| record.is(kind, id));

        EnableCard::of(folder, record)
    }

    pub(crate) fn folder(&self) -> &Loaded {
        &self.folder
    }

    pub(crate) fn title(&self) -> SharedString {
        rox_i18n::t!(
            "settings-plugins-card-title",
            name = plain(&self.name, NAME_MAX, false)
        )
    }

    pub(crate) fn cautious(&self) -> bool {
        self.tone() != Tone::Calm
    }

    fn tone(&self) -> Tone {
        match &self.tier {
            Some(
                tier @ Tier::Sandboxed {
                    interpreter, gaps, ..
                },
            ) => match asks_past(tier) || !interpreter.is_empty() || gaps.any() || gaps.hosts {
                true => Tone::Caution,
                false => Tone::Calm,
            },
            _ => Tone::Strong,
        }
    }

    fn says(&self, grant: Grant) -> bool {
        !is_ask(grant) || self.tier.as_ref().is_some_and(Tier::sandboxed)
    }

    pub(crate) fn model(&self) -> Model {
        let renderer = self.manifest.is_renderer();

        let gets = match self.tier.as_ref().is_some_and(Tier::sandboxed) {
            true => rox_i18n::t!("settings-plugins-card-gets"),
            false => rox_i18n::t!("settings-plugins-card-gets-loose"),
        };

        let mut sections = Vec::new();
        sections.extend(match renderer {
            true => Section::of(gets, self.access_rows()),
            false => Section::of(rox_i18n::t!("settings-plugins-card-adds"), self.adds_rows()),
        });
        sections.extend(Section::of(
            rox_i18n::t!("settings-plugins-card-programs"),
            self.program_rows(),
        ));

        Model {
            title: self.title(),
            name: plain(&self.name, NAME_MAX, false).into(),
            renderer,
            kind: self.kind(),
            byline: self.byline(),
            purpose: renderer.then(|| rox_i18n::t!("settings-plugins-card-purpose-renderer")),
            why: self.why(),
            description: self.description(),
            runs: self.runs(),
            sections,
        }
    }

    fn kind(&self) -> SharedString {
        let caps = &self.manifest.capabilities;
        if caps.renderer.is_some() {
            return rox_i18n::t!("settings-plugins-card-kind-renderer");
        }

        let roles: Vec<SharedString> = [
            ("settings-plugins-card-role-source", caps.source.is_some()),
            ("settings-plugins-card-role-panels", !caps.panels.is_empty()),
            ("settings-plugins-card-role-providers", caps.providers.any()),
        ]
        .into_iter()
        .filter(|(_, declared)| *declared)
        .map(|(key, _)| rox_i18n::t!(key))
        .collect();

        match roles.is_empty() {
            true => rox_i18n::t!("settings-plugins-card-kind-plugin"),
            false => rox_i18n::t!(
                "settings-plugins-card-kind-plugin-roles",
                roles = roles.join(", ")
            ),
        }
    }

    fn byline(&self) -> SharedString {
        let manifest = &self.manifest;
        let mut byline = Vec::new();

        let author = plain(&manifest.meta.author, NAME_MAX, false);
        if !author.is_empty() {
            byline.push(rox_i18n::t!("workspace-byline-author", author = author).to_string());
        }
        byline.push(
            rox_i18n::t!(
                "workspace-byline-version",
                version = plain(&manifest.version, VERSION_MAX, false)
            )
            .to_string(),
        );

        let label = manifest
            .capabilities
            .renderer
            .as_ref()
            .map(|cap| plain(&cap.label, NAME_MAX, false))
            .unwrap_or_default();
        if !label.is_empty() && label != plain(&manifest.name, NAME_MAX, false) {
            byline.push(rox_i18n::t!("settings-plugins-card-listed-as", label = label).to_string());
        }

        byline.join(", ").into()
    }

    fn description(&self) -> Option<SharedString> {
        let text = plain(&self.manifest.meta.description, DESCRIPTION_MAX, true);
        (!text.is_empty()).then(|| text.into())
    }

    fn why(&self) -> Vec<Item> {
        let manifest = &self.manifest;
        let mut items = Vec::new();

        let declared = matches!(self.since, Some(Since::Declared(_)));
        if let Some(Since::Declared(changes)) = &self.since {
            items.extend(
                changes
                    .iter()
                    .filter(|change| match change {
                        Change::Grant(grant) => self.says(*grant),
                        _ => true,
                    })
                    .map(|change| self.change_item(change)),
            );
        }
        items.extend(
            self.dropped
                .iter()
                .filter(|grant| self.says(**grant))
                .map(|grant| Item {
                    mark: Some(Mark::Removed),
                    text: grant_name(*grant),
                }),
        );

        let moved = match (&self.approved_tier, &self.tier) {
            (Some(was), Some(now)) if !declared && !now.covered_by(was) => Some(
                match without_interpreter(was) == without_interpreter(&now.key()) {
                    true if !manifest.programs.is_empty() => "settings-plugins-card-programs-moved",
                    true => "settings-plugins-card-interpreter-moved",
                    false => "settings-plugins-card-sandbox-changed",
                },
            ),
            _ => None,
        };
        if let Some(moved) = moved {
            items.push(Item {
                mark: Some(Mark::Changed),
                text: rox_i18n::t!(moved),
            });
        }

        let upgraded = self.since.is_some()
            && self.approved_tier.is_none()
            && !manifest.is_renderer()
            && self.tier.as_ref().is_some_and(Tier::sandboxed);
        if upgraded {
            items.push(Item {
                mark: Some(Mark::Changed),
                text: rox_i18n::t!("settings-plugins-card-now-sandboxed"),
            });
        }

        let note = match &self.since {
            Some(Since::Manifest) => Some("settings-plugins-card-why-manifest"),
            Some(Since::Files) if manifest.is_renderer() => {
                Some("settings-plugins-card-unchanged-renderer")
            }
            Some(Since::Files) => Some("settings-plugins-card-unchanged"),
            _ => None,
        };
        items.extend(note.map(|key| Item {
            mark: None,
            text: rox_i18n::t!(key),
        }));

        items
    }

    fn change_item(&self, change: &Change) -> Item {
        let (mark, text) = match change {
            Change::CapabilityAdded(name) => (
                Mark::New,
                rox_i18n::t!(
                    "settings-plugins-change-capability",
                    name = plain(name, NAME_MAX, false)
                ),
            ),
            Change::CapabilityRemoved(name) => (
                Mark::Removed,
                rox_i18n::t!(
                    "settings-plugins-change-capability",
                    name = plain(name, NAME_MAX, false)
                ),
            ),
            Change::ProgramAdded(program) => (
                Mark::New,
                rox_i18n::t!(
                    "settings-plugins-change-program-item",
                    program = plain(program, NAME_MAX, false)
                ),
            ),
            Change::Scrobble(on) => (
                on_off(*on),
                rox_i18n::t!("settings-plugins-change-scrobble"),
            ),
            Change::Entry => (Mark::Changed, rox_i18n::t!("settings-plugins-change-entry")),
            Change::ActionAdded(label) => (
                Mark::New,
                rox_i18n::t!(
                    "settings-plugins-change-action",
                    label = plain(label, NAME_MAX, false)
                ),
            ),
            Change::ActionChanged(label) => (
                Mark::Changed,
                rox_i18n::t!(
                    "settings-plugins-change-action",
                    label = plain(label, NAME_MAX, false)
                ),
            ),
            Change::ProviderAdded(domain) => (
                Mark::New,
                rox_i18n::t!(
                    "settings-plugins-change-offers",
                    domain = domain_name(*domain).to_string()
                ),
            ),
            Change::Grant(grant) => (
                match self.had.contains(grant) {
                    true => Mark::Changed,
                    false => Mark::New,
                },
                grant_name(*grant),
            ),
            Change::Unconfined(on) => (
                on_off(*on),
                rox_i18n::t!("settings-plugins-change-unconfined"),
            ),
        };

        Item {
            mark: Some(mark),
            text,
        }
    }

    fn runs(&self) -> Runs {
        let loose = || rox_i18n::t!("settings-plugins-card-not-sandboxed");
        let renderer = self.manifest.is_renderer();

        let Some(tier) = &self.tier else {
            return Runs {
                tone: Tone::Strong,
                lines: vec![loose()],
                asks: None,
                gaps: None,
            };
        };

        let lines = match tier {
            Tier::Sandboxed {
                network,
                hosts,
                folders,
                picked,
                interpreter,
                gaps,
            } => vec![
                sandboxed_line(
                    !folders.is_empty() || !picked.is_empty() || !interpreter.is_empty(),
                    match (*network, hosts.is_empty()) {
                        (true, _) => Some(Reach::Any),
                        (false, true) => None,
                        (false, false) if gaps.hosts => Some(Reach::Any),
                        (false, false) => Some(Reach::Listed),
                    },
                ),
                match renderer {
                    true => rox_i18n::t!("settings-plugins-card-sandboxed-uses"),
                    false => rox_i18n::t!("settings-plugins-card-sandboxed-uses-plugin"),
                },
            ],

            Tier::Unconfined => vec![loose(), rox_i18n::t!("settings-plugins-card-unconfined")],

            Tier::Permissions(why) => vec![loose(), no_sandbox(why, renderer)],
        };

        let mut asks: Vec<Row> = host::grants(&self.manifest)
            .into_iter()
            .filter(|grant| is_ask(*grant) && self.says(*grant))
            .map(|grant| self.grant_row(grant))
            .collect();
        let mut gaps = Vec::new();

        if let Tier::Sandboxed {
            interpreter,
            gaps: open,
            ..
        } = tier
        {
            if !interpreter.is_empty() {
                let paths: Vec<String> = interpreter
                    .iter()
                    .map(|path| path.display().to_string())
                    .collect();

                // A program of the package's own has no interpreter: what it's given outside
                // the system's folders are the libraries it was built against.
                let script = matches!(self.manifest.entry, Entry::Script(_));
                let key = match script && self.manifest.programs.is_empty() {
                    true => "settings-plugins-card-ask-interpreter",
                    false => "settings-plugins-card-ask-programs",
                };
                asks.push(Row::new(
                    icons::SQUARE_TERMINAL,
                    rox_i18n::t!(key),
                    Some(rox_i18n::t!(
                        "settings-plugins-card-ask-interpreter-note",
                        paths = paths.join(", ")
                    )),
                ));
            }

            let gap = |key: &str| Row::new(icons::ALERT, rox_i18n::t!(key), None);
            if open.signals {
                gaps.push(gap("settings-plugins-card-gap-signals"));
            }
            if open.truncate {
                gaps.push(gap("settings-plugins-card-gap-truncate"));
            }
            if open.hosts {
                gaps.push(gap("settings-plugins-card-gap-hosts"));
            }
            if open.registry {
                gaps.push(gap("settings-plugins-card-gap-registry-windows"));
            }
            if open.drives {
                gaps.push(gap("settings-plugins-card-gap-drives-windows"));
            }
            if open.store {
                gaps.push(gap("settings-plugins-card-gap-store"));
            }
        }

        // The kernel isn't what falls short on Windows, where the gaps are AppContainer's, or
        // when Nix doesn't answer.
        let store = matches!(tier, Tier::Sandboxed { gaps, .. } if gaps.store);
        let heading = match (cfg!(windows), store) {
            (true, _) => "settings-plugins-card-gaps-windows",
            (false, true) => "settings-plugins-card-gaps-system",
            (false, false) => "settings-plugins-card-gaps",
        };

        Runs {
            tone: self.tone(),
            lines,
            asks: Section::of(rox_i18n::t!("settings-plugins-card-asks"), asks),
            gaps: Section::of(rox_i18n::t!(heading), gaps),
        }
    }

    fn access_rows(&self) -> Vec<Row> {
        host::grants(&self.manifest)
            .into_iter()
            .filter(|grant| !is_ask(*grant))
            .map(|grant| self.grant_row(grant))
            .collect()
    }

    fn grant_row(&self, grant: Grant) -> Row {
        let t = |key: &str| Some(rox_i18n::t!(key));
        let read_only = || t("settings-plugins-card-ask-read-note");
        let network_note = match cfg!(windows) {
            true => "settings-plugins-card-ask-network-note-windows",
            false => "settings-plugins-card-ask-network-note",
        };

        let (icon, text, note) = match grant {
            Grant::MusicSignals => (
                icons::ACTIVITY,
                rox_i18n::t!("settings-plugins-card-gets-signals"),
                None,
            ),
            Grant::Pointer => (
                icons::POINTER,
                rox_i18n::t!("settings-plugins-card-gets-pointer"),
                None,
            ),
            Grant::WantedSignals => (
                icons::AUDIO_WAVEFORM,
                rox_i18n::t!("settings-plugins-card-gets-wanted"),
                t("settings-plugins-card-gets-wanted-note"),
            ),
            Grant::Palette => (
                icons::PALETTE,
                rox_i18n::t!("settings-plugins-card-gets-palette"),
                t("settings-plugins-card-gets-palette-note"),
            ),
            Grant::Cover => (
                icons::IMAGE,
                rox_i18n::t!("settings-plugins-card-gets-cover"),
                None,
            ),
            Grant::Spectrum => (
                icons::AUDIO_LINES,
                rox_i18n::t!("settings-plugins-card-gets-spectrum"),
                t("settings-plugins-card-gets-spectrum-note"),
            ),
            Grant::Tags => (
                icons::TAG,
                rox_i18n::t!("settings-plugins-card-gets-tags"),
                t("settings-plugins-card-gets-tags-note"),
            ),
            Grant::Network => (
                icons::GLOBE,
                rox_i18n::t!("settings-plugins-card-ask-network"),
                t(network_note),
            ),
            Grant::Hosts => {
                let hosts = host_lines(&self.manifest);
                let note = (hosts.len() <= HOSTS_OPEN).then(|| hosts.join("\n").into());
                (
                    icons::GLOBE,
                    rox_i18n::t!("settings-plugins-card-ask-hosts", count = hosts.len()),
                    note,
                )
            }
            Grant::ReadLibrary => (
                icons::MUSIC,
                rox_i18n::t!("settings-plugins-card-ask-library"),
                read_only(),
            ),
            Grant::ReadFolders => (
                icons::FOLDER,
                rox_i18n::t!(
                    "settings-plugins-card-ask-folders",
                    folders = folder_list(&self.manifest)
                ),
                read_only(),
            ),
            Grant::PickedFolder => (
                icons::FOLDER,
                rox_i18n::t!("settings-plugins-card-ask-picked"),
                Some(rox_i18n::t!(
                    "settings-plugins-card-ask-picked-note",
                    fields = picked_titles(&self.manifest)
                )),
            ),
        };

        let detail = match grant {
            Grant::WantedSignals => {
                let signals = wanted_signals(&self.manifest);
                Some(Detail {
                    summary: rox_i18n::t!(
                        "settings-plugins-card-gets-wanted-count",
                        count = signals.len()
                    ),
                    lines: signals.into_iter().map(Into::into).collect(),
                })
            }

            Grant::Hosts => {
                let hosts = host_lines(&self.manifest);
                (hosts.len() > HOSTS_OPEN).then(|| Detail {
                    summary: rox_i18n::t!("settings-plugins-card-hosts-count", count = hosts.len()),
                    lines: hosts,
                })
            }
            _ => None,
        };

        let unheld = matches!(&self.tier, Some(Tier::Sandboxed { gaps, .. }) if gaps.hosts);
        let reach = match grant {
            Grant::Network => Some(Reach::Any),
            Grant::Hosts if unheld => Some(Reach::Any),
            Grant::Hosts => Some(Reach::Listed),
            _ => None,
        };

        Row {
            icon,
            grant: Some(grant),
            text,
            note,
            detail,
            sends: reach.map(|reach| sends(&given(&self.manifest), reach)),
        }
    }

    fn adds_rows(&self) -> Vec<Row> {
        let caps = &self.manifest.capabilities;
        let t = |key: &str| rox_i18n::t!(key);
        let mut rows = Vec::new();

        if let Some(source) = &caps.source {
            rows.push(Row::new(
                icons::DATABASE,
                t("settings-plugins-card-adds-source"),
                Some(rox_i18n::t!(
                    "settings-plugins-card-adds-source-note",
                    label = plain(&source.label, NAME_MAX, false)
                )),
            ));
            if source.scrobble {
                rows.push(Row::new(
                    icons::CLOUD_UPLOAD,
                    t("settings-plugins-card-adds-scrobbles"),
                    Some(t("settings-plugins-card-adds-scrobbles-note")),
                ));
            }
            if source.lyrics {
                rows.push(Row::new(
                    icons::FILE_TEXT,
                    t("settings-plugins-card-adds-lyrics"),
                    Some(t("settings-plugins-card-adds-lyrics-note")),
                ));
            }
            if source.favourites.is_some() {
                rows.push(Row::new(
                    icons::HEART,
                    t("settings-plugins-card-adds-favourites"),
                    Some(t("settings-plugins-card-adds-favourites-note")),
                ));
            }
            if source.ratings {
                rows.push(Row::new(
                    icons::STAR,
                    t("settings-plugins-card-adds-ratings"),
                    Some(t("settings-plugins-card-adds-ratings-note")),
                ));
            }
            if source.plays {
                rows.push(Row::new(
                    icons::ACTIVITY,
                    t("settings-plugins-card-adds-plays"),
                    Some(t("settings-plugins-card-adds-plays-note")),
                ));
            }
            if source.play_counts {
                rows.push(Row::new(
                    icons::HASH,
                    t("settings-plugins-card-adds-play-counts"),
                    Some(t("settings-plugins-card-adds-play-counts-note")),
                ));
            }
            if let Some(playlists) = source.playlists {
                rows.push(Row::new(
                    icons::LIST_MUSIC,
                    t("settings-plugins-card-adds-playlists"),
                    Some(playlists_note(playlists)),
                ));
            }
            if !source.actions.is_empty() {
                let labels: Vec<String> = source
                    .actions
                    .iter()
                    .map(|action| plain(&action.label, NAME_MAX, false))
                    .collect();
                rows.push(Row::new(
                    icons::MENU,
                    t("settings-plugins-card-adds-actions"),
                    Some(labels.join(", ").into()),
                ));
            }
        }

        if !caps.panels.is_empty() {
            let names: Vec<String> = caps
                .panels
                .iter()
                .map(|panel| plain(&panel.name, NAME_MAX, false))
                .collect();
            rows.push(Row::new(
                icons::LAYOUT_DASHBOARD,
                t("settings-plugins-card-adds-panels"),
                Some(rox_i18n::t!(
                    "settings-plugins-card-adds-panels-note",
                    panels = names.join(", ")
                )),
            ));

            // A panel's buttons show whatever icon and tooltip the plugin picked, so the card
            // names what each panel can run before the user switches it on.
            for panel in &caps.panels {
                let commands = panel_commands(&panel.preset);
                if commands.is_empty() {
                    continue;
                }

                rows.push(Row::new(
                    icons::KEYBOARD,
                    rox_i18n::t!(
                        "settings-plugins-card-panel-runs",
                        panel = plain(&panel.name, NAME_MAX, false)
                    ),
                    Some(commands.join(", ").into()),
                ));
            }
        }

        let providers = caps.providers;
        if providers.any() {
            let domains: Vec<SharedString> = ProviderDomain::ALL
                .into_iter()
                .filter(|domain| providers.has(*domain))
                .map(domain_name)
                .collect();
            rows.push(Row::new(
                icons::TAG,
                rox_i18n::t!(
                    "settings-plugins-card-adds-providers",
                    domains = domains.join(", ")
                ),
                Some(t("settings-plugins-card-adds-providers-note")),
            ));
        }

        rows
    }

    fn program_rows(&self) -> Vec<Row> {
        let mut rows: Vec<Row> = self.start_row().into_iter().collect();

        rows.extend(self.folder.programs.iter().map(|(program, found)| {
            Row::new(
                icons::SQUARE_TERMINAL,
                rox_i18n::t!(match found {
                    true => "settings-plugins-card-program-found",
                    false => "settings-plugins-card-program-missing",
                }),
                Some(plain(program, NAME_MAX, false).into()),
            )
        }));

        rows
    }

    /// The arguments are part of what's approved, so they're shown whole: the manifest refuses
    /// any the card couldn't show as they run.
    fn start_row(&self) -> Option<Row> {
        let Entry::Script(script) = &self.manifest.entry else {
            return None;
        };
        if script.args.is_empty() {
            return None;
        }

        let line = std::iter::once(plain(&script.interpreter, NAME_MAX, false))
            .chain(script.args.iter().cloned())
            .chain(std::iter::once(plain(&script.path, DESCRIPTION_MAX, false)))
            .collect::<Vec<_>>()
            .join(" ");

        Some(Row::new(
            icons::SQUARE_TERMINAL,
            rox_i18n::t!("settings-plugins-card-starts-as"),
            Some(line.into()),
        ))
    }

    pub(crate) fn body(&self) -> Div {
        div().flex().flex_col().child(CardView {
            model: self.model(),
            open: self.open.clone(),
            previews: crate::previews::Set::of_plugin(&self.folder),
        })
    }

    pub(crate) fn accept(self, cx: &mut App) {
        let tier = self.tier.as_ref().map(Tier::key);
        host::approve_as(&self.folder, tier, cx);
    }
}

/// The card's Switch On, the same on every surface that raises it.
pub(crate) fn switch_on_button(
    cautious: bool,
    on_click: impl Fn(&settings_ui::Press, &mut Window, &mut App) + 'static,
) -> settings_ui::DialogButton {
    // No key accepts this card: an Enter meant for something else once approved packages.
    settings_ui::dialog_button(
        rox_i18n::t!("settings-plugins-switch-on"),
        !cautious,
        on_click,
    )
    .click_only()
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum CardKey {
    Cancel,
    Swallow,
    Pass,
}

/// Enter is swallowed, so it neither accepts the card nor reaches whatever is under it.
pub(crate) fn card_key(key: &str) -> CardKey {
    match key {
        "escape" => CardKey::Cancel,
        "enter" => CardKey::Swallow,
        _ => CardKey::Pass,
    }
}

pub(crate) fn is_ask(grant: Grant) -> bool {
    matches!(
        grant,
        Grant::Network
            | Grant::Hosts
            | Grant::ReadLibrary
            | Grant::ReadFolders
            | Grant::PickedFolder
    )
}

/// One clause for files and one for the network, so it never states a limit and takes it back.
pub(crate) fn sandboxed_line(reads: bool, reach: Option<Reach>) -> SharedString {
    rox_i18n::t!(match (reads, reach) {
        (false, None) => "settings-plugins-card-sandboxed",
        (false, Some(Reach::Any)) => "settings-plugins-card-sandboxed-network",
        (false, Some(Reach::Listed)) => "settings-plugins-card-sandboxed-hosts",
        (true, None) => "settings-plugins-card-sandboxed-folders",
        (true, Some(Reach::Any)) => "settings-plugins-card-sandboxed-folders-network",
        (true, Some(Reach::Listed)) => "settings-plugins-card-sandboxed-folders-hosts",
    })
}

fn asks_past(tier: &Tier) -> bool {
    match tier {
        Tier::Sandboxed {
            network,
            hosts,
            folders,
            picked,
            ..
        } => *network || !hosts.is_empty() || !folders.is_empty() || !picked.is_empty(),
        _ => false,
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Reach {
    Listed,
    Any,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum Given {
    Library,
    Folders { names: String, count: usize },
    Picked,
    Settings { secret: bool },
    Browsing(String),
    Unknown(String),
    ActionParams,
    Lyrics,
    Tags,
    Artists,
    Cover,
    PlayingTags,
    Signals,
    Spectrum,
    Palette,
    Pointer,
    Paths,
}

pub(crate) fn given(manifest: &Manifest) -> Vec<Given> {
    let caps = &manifest.capabilities;
    let grants = host::grants(manifest);
    let mut given = Vec::new();

    if grants.contains(&Grant::ReadLibrary) {
        given.push(Given::Library);
    }
    if grants.contains(&Grant::ReadFolders) {
        let count = match &caps.renderer {
            Some(cap) => cap.access.folders(),
            None => caps
                .sandbox
                .as_ref()
                .map(|access| access.folders())
                .unwrap_or_default(),
        }
        .into_iter()
        .filter(|folder| *folder != Folder::Library)
        .count();
        given.push(Given::Folders {
            names: folder_list(manifest),
            count,
        });
    }
    if grants.contains(&Grant::PickedFolder) {
        given.push(Given::Picked);
    }

    let fields = manifest.config_schema["properties"].as_object();
    if !manifest.is_renderer() && fields.is_some_and(|fields| !fields.is_empty()) {
        let secret = fields
            .into_iter()
            .flatten()
            .any(|(_, field)| field["format"] == "password");
        given.push(Given::Settings { secret });
    }

    if let Some(source) = &caps.source {
        let name = plain(&manifest.name, NAME_MAX, false);
        given.push(Given::Browsing(name.clone()));
        given.push(Given::Unknown(name));
        let asks = |params: &serde_json::Value| {
            params["properties"]
                .as_object()
                .is_some_and(|fields| !fields.is_empty())
        };
        if source.actions.iter().any(|action| asks(&action.params)) {
            given.push(Given::ActionParams);
        }
    }

    let providers = caps.providers;
    for (domain, said) in [
        (ProviderDomain::Lyrics, Given::Lyrics),
        (ProviderDomain::Metadata, Given::Tags),
        (ProviderDomain::Artist, Given::Artists),
    ] {
        if !manifest.is_renderer() && providers.has(domain) {
            given.push(said);
        }
    }

    for (grant, said) in [
        (Grant::Cover, Given::Cover),
        (Grant::Tags, Given::PlayingTags),
        (Grant::MusicSignals, Given::Signals),
        (Grant::Spectrum, Given::Spectrum),
        (Grant::Palette, Given::Palette),
        (Grant::Pointer, Given::Pointer),
    ] {
        if grants.contains(&grant) {
            given.push(said);
        }
    }

    given.push(Given::Paths);
    given
}

pub(crate) fn sends(given: &[Given], reach: Reach) -> SharedString {
    let what: Vec<SharedString> = given
        .iter()
        .map(|given| match given {
            Given::Library => rox_i18n::t!("settings-plugins-card-sends-library"),
            Given::Folders { names, count } => rox_i18n::t!(
                "settings-plugins-card-sends-folders",
                folders = names.as_str(),
                count = *count
            ),
            Given::Picked => rox_i18n::t!("settings-plugins-card-sends-picked"),
            Given::Settings { secret: false } => {
                rox_i18n::t!("settings-plugins-card-sends-settings")
            }
            Given::Settings { secret: true } => {
                rox_i18n::t!("settings-plugins-card-sends-settings-secret")
            }
            Given::Browsing(name) => {
                rox_i18n::t!("settings-plugins-card-sends-browsing", name = name.as_str())
            }
            Given::Unknown(name) => {
                rox_i18n::t!("settings-plugins-card-sends-unknown", name = name.as_str())
            }
            Given::ActionParams => rox_i18n::t!("settings-plugins-card-sends-action-params"),
            Given::Lyrics => rox_i18n::t!("settings-plugins-card-sends-lyrics"),
            Given::Tags => rox_i18n::t!("settings-plugins-card-sends-tags"),
            Given::Artists => rox_i18n::t!("settings-plugins-card-sends-artists"),
            Given::Cover => rox_i18n::t!("settings-plugins-card-sends-cover"),
            Given::PlayingTags => rox_i18n::t!("settings-plugins-card-sends-playing-tags"),
            Given::Signals => rox_i18n::t!("settings-plugins-card-sends-signals"),
            Given::Spectrum => rox_i18n::t!("settings-plugins-card-sends-spectrum"),
            Given::Palette => rox_i18n::t!("settings-plugins-card-sends-palette"),
            Given::Pointer => rox_i18n::t!("settings-plugins-card-sends-pointer"),
            Given::Paths => rox_i18n::t!("settings-plugins-card-sends-paths"),
        })
        .collect();
    let what = what.join(&rox_i18n::t!("settings-plugins-card-sends-join"));

    match reach {
        Reach::Listed => rox_i18n::t!("settings-plugins-card-sends-listed", what = what),
        Reach::Any => rox_i18n::t!("settings-plugins-card-sends-any", what = what),
    }
}

pub(crate) fn host_lines(manifest: &Manifest) -> Vec<SharedString> {
    let hosts = manifest
        .capabilities
        .sandbox
        .as_ref()
        .map(|access| access.host_list().to_vec())
        .unwrap_or_default();

    hosts.iter().map(|written| host_line(written)).collect()
}

pub(crate) fn host_line(written: &str) -> SharedString {
    use rox_plugins::hosts::{Name, Target};

    let shown = plain(written, NAME_MAX * 4, false);
    let Ok(target) = Target::parse(written) else {
        return shown.into();
    };

    let mut about: Vec<SharedString> = Vec::new();
    if let Name::Wildcard(parent) = &target.name {
        about.push(rox_i18n::t!(
            "settings-plugins-card-host-wildcard",
            parent = parent.as_str()
        ));
    }
    if target.private() {
        about.push(rox_i18n::t!("settings-plugins-card-host-private"));
    }
    if target.plain {
        about.push(rox_i18n::t!("settings-plugins-card-host-plain"));
    }

    match about.is_empty() {
        true => shown.into(),
        false => rox_i18n::t!(
            "settings-plugins-card-host-line",
            host = shown,
            about = about.join(", ")
        ),
    }
}

fn picked_titles(manifest: &Manifest) -> String {
    let keys = manifest
        .capabilities
        .sandbox
        .as_ref()
        .map(|access| access.picked())
        .unwrap_or_default();

    keys.iter()
        .map(|key| {
            let title = manifest.config_schema["properties"][key.as_str()]["title"]
                .as_str()
                .filter(|title| !title.trim().is_empty())
                .unwrap_or(key);
            plain(title, NAME_MAX, false)
        })
        .collect::<Vec<_>>()
        .join(", ")
}

fn on_off(on: bool) -> Mark {
    match on {
        true => Mark::New,
        false => Mark::Removed,
    }
}

fn without_interpreter(key: &str) -> String {
    let mut parts = key.split(" run:");
    let mut kept = parts.next().unwrap_or_default().to_string();
    for part in parts {
        if let Some(at) = part.find(" gap:") {
            kept.push_str(&part[at..]);
        }
    }
    kept
}

fn grant_name(grant: Grant) -> SharedString {
    rox_i18n::t!(match grant {
        Grant::MusicSignals => "settings-plugins-card-grant-signals",
        Grant::Pointer => "settings-plugins-card-grant-pointer",
        Grant::WantedSignals => "settings-plugins-card-grant-wanted",
        Grant::Palette => "settings-plugins-card-grant-palette",
        Grant::Cover => "settings-plugins-card-grant-cover",
        Grant::Spectrum => "settings-plugins-card-grant-spectrum",
        Grant::Tags => "settings-plugins-card-grant-tags",
        Grant::Network => "settings-plugins-card-grant-network",
        Grant::ReadLibrary => "settings-plugins-card-grant-library",
        Grant::ReadFolders => "settings-plugins-card-grant-folders",
        Grant::Hosts => "settings-plugins-card-grant-hosts",
        Grant::PickedFolder => "settings-plugins-card-grant-picked",
    })
}

fn folder_list(manifest: &Manifest) -> String {
    let caps = &manifest.capabilities;
    let folders = match &caps.renderer {
        Some(cap) => cap.access.folders(),
        None => caps
            .sandbox
            .as_ref()
            .map(|access| access.folders())
            .unwrap_or_default(),
    };

    folders
        .into_iter()
        .filter_map(|folder| match folder {
            Folder::Library => None,
            Folder::Music => Some(rox_i18n::t!("settings-plugins-folder-music")),
            Folder::Pictures => Some(rox_i18n::t!("settings-plugins-folder-pictures")),
            Folder::Videos => Some(rox_i18n::t!("settings-plugins-folder-videos")),
            Folder::Documents => Some(rox_i18n::t!("settings-plugins-folder-documents")),
            Folder::Downloads => Some(rox_i18n::t!("settings-plugins-folder-downloads")),
        })
        .collect::<Vec<_>>()
        .join(", ")
}

fn wanted_signals(manifest: &Manifest) -> Vec<String> {
    let wanted = manifest
        .capabilities
        .renderer
        .as_ref()
        .map(|cap| cap.signals.as_slice())
        .unwrap_or_default();

    let adding = rox_services::renderers::signals_to_add(wanted, &[]);
    adding
        .iter()
        .map(|signal| crate::canvas::target::signal_words(signal, &adding))
        .collect()
}

fn domain_name(domain: ProviderDomain) -> SharedString {
    match domain {
        ProviderDomain::Lyrics => rox_i18n::t!("settings-plugins-domain-lyrics"),
        ProviderDomain::Metadata => rox_i18n::t!("settings-plugins-domain-metadata"),
        ProviderDomain::Artist => rox_i18n::t!("settings-plugins-domain-artist"),
    }
}

// ── The view ──

#[derive(IntoElement)]
struct CardView {
    model: Model,
    open: Rc<Open>,
    previews: Option<crate::previews::Set>,
}

impl RenderOnce for CardView {
    fn render(self, window: &mut Window, _cx: &mut App) -> impl IntoElement {
        let host = window.current_view();
        let Model {
            name,
            renderer,
            kind,
            byline,
            purpose,
            why,
            description,
            runs,
            sections,
            ..
        } = self.model;
        let open = self.open;
        let key = format!("enable-{name}");

        let mut card = div()
            .flex()
            .flex_col()
            .gap(tokens::SPACE_MD + tokens::SPACE_XS);
        let mut head = Some(package_card::Head {
            icon: match renderer {
                true => icons::MONITOR_PLAY,
                false => icons::PLUG,
            },
            kind,
            name,
            byline: Some(byline),
            purpose,
        });
        let mut why = Some(why);
        let mut authors = package_card::Authors::of(self.previews, description, None);
        let mut runs = Some(runs);
        let mut sections = Some(sections);

        for part in ORDER {
            let drawn: Option<AnyElement> = match part {
                Part::Head => head
                    .take()
                    .map(|head| package_card::head(head).into_any_element()),
                Part::Why => why
                    .take()
                    .filter(|items| !items.is_empty())
                    .map(|items| why_view(items).into_any_element()),
                Part::Authors => authors.take().map(|authors| {
                    package_card::AuthorsView::new(authors, key.clone()).into_any_element()
                }),
                Part::Runs => runs
                    .take()
                    .map(|runs| runs_view(runs, &open, host).into_any_element()),
                Part::Sections => sections
                    .take()
                    .filter(|sections| !sections.is_empty())
                    .map(|sections| sections_view(sections, &open, host).into_any_element()),
            };
            card = card.children(drawn);
        }

        card
    }
}

fn chip(text: SharedString, color: Rgba, bg: Rgba) -> Div {
    div()
        .flex_none()
        .px(tokens::SPACE_XS)
        .rounded(tokens::RADIUS)
        .text_xs()
        .text_color(color)
        .bg(bg)
        .child(text)
}

fn why_view(items: Vec<Item>) -> Div {
    let accent = palette::accent();

    div()
        .flex_none()
        .flex()
        .flex_col()
        .gap(tokens::SPACE_XS)
        .p(tokens::SPACE_MD)
        .rounded(tokens::RADIUS)
        .bg(palette::alpha(accent, 0x1c))
        .border_1()
        .border_color(palette::alpha(accent, 0x66))
        .child(
            div()
                .flex()
                .flex_row()
                .items_center()
                .gap(tokens::SPACE_SM)
                .child(
                    svg()
                        .path(icons::REFRESH_CW)
                        .size(px(14.))
                        .flex_none()
                        .text_color(accent),
                )
                .child(
                    div()
                        .text_xs()
                        .font_weight(FontWeight::SEMIBOLD)
                        .text_color(palette::text_bright())
                        .child(rox_i18n::t!("settings-plugins-card-changed")),
                ),
        )
        .children(items.into_iter().map(|item| {
            let mark = item.mark.map(|mark| {
                let (key, color) = match mark {
                    Mark::New => ("settings-plugins-card-mark-new", palette::tone_warn()),
                    Mark::Removed => ("settings-plugins-card-mark-removed", palette::text_muted()),
                    Mark::Changed => ("settings-plugins-card-mark-changed", accent),
                };
                chip(rox_i18n::t!(key), color, palette::alpha(color, 0x24))
            });

            div()
                .flex()
                .flex_row()
                .items_start()
                .gap(tokens::SPACE_SM)
                .pl(px(14.) + tokens::SPACE_SM)
                .children(mark)
                .child(
                    div()
                        .min_w_0()
                        .flex_1()
                        .text_xs()
                        .text_color(palette::text())
                        .child(item.text),
                )
        }))
}

fn runs_view(runs: Runs, open: &Rc<Open>, host: EntityId) -> Div {
    let color = runs.tone.color();
    let strong = runs.tone == Tone::Strong;
    let mut lines = runs.lines.into_iter();

    let sentence = div()
        .flex()
        .flex_row()
        .items_start()
        .gap(tokens::SPACE_SM)
        .child(
            svg()
                .path(runs.tone.icon())
                .size(px(16.))
                .mt(px(1.))
                .flex_none()
                .text_color(color),
        )
        .child(
            div()
                .min_w_0()
                .flex_1()
                .flex()
                .flex_col()
                .gap(tokens::SPACE_XS)
                .children(lines.next().map(|line| {
                    div()
                        .text_color(palette::text_bright())
                        .when(strong, |d| d.font_weight(FontWeight::SEMIBOLD))
                        .child(line)
                }))
                .children(
                    lines.map(|line| div().text_xs().text_color(palette::text()).child(line)),
                ),
        );

    div()
        .flex_none()
        .flex()
        .flex_col()
        .gap(tokens::SPACE_SM)
        .p(tokens::SPACE_MD)
        .rounded(tokens::RADIUS)
        .bg(palette::alpha(color, if strong { 0x30 } else { 0x1c }))
        .border_1()
        .border_color(match strong {
            true => color,
            false => palette::alpha(color, 0x66),
        })
        .child(sentence)
        .children(
            [runs.asks, runs.gaps]
                .into_iter()
                .flatten()
                .map(|section| section_view(section, color, open, host)),
        )
}

fn sections_view(sections: Vec<Section>, open: &Rc<Open>, host: EntityId) -> Div {
    div()
        .flex_none()
        .flex()
        .flex_col()
        .gap(tokens::SPACE_MD)
        .children(
            sections
                .into_iter()
                .map(|section| section_view(section, palette::text_muted(), open, host)),
        )
}

fn section_view(section: Section, tint: Rgba, open: &Rc<Open>, host: EntityId) -> Div {
    div()
        .flex()
        .flex_col()
        .gap(tokens::SPACE_SM)
        .child(
            div()
                .text_xs()
                .font_weight(FontWeight::SEMIBOLD)
                .text_color(palette::text())
                .child(section.heading),
        )
        .children(
            section
                .rows
                .into_iter()
                .map(|row| row_view(row, tint, open, host)),
        )
}

fn row_view(row: Row, tint: Rgba, open: &Rc<Open>, host: EntityId) -> Div {
    let detail = row.detail.map(|detail| {
        let shown = open.signals.get();
        let open = open.clone();
        let toggle = settings_ui::small_button(
            detail.summary,
            match shown {
                true => icons::CHEVRON_DOWN,
                false => icons::CHEVRON_RIGHT,
            },
            false,
            move |_, window, cx| {
                open.signals.set(!open.signals.get());
                cx.notify(host);
                window.refresh();
            },
        )
        .keyed("enable-card-signals");

        div()
            .flex()
            .flex_col()
            .items_start()
            .gap(tokens::SPACE_XS)
            .pt(tokens::SPACE_XS)
            .child(toggle)
            .when(shown, |d| {
                d.children(detail.lines.into_iter().map(|line| {
                    div()
                        .text_xs()
                        .text_color(palette::text_muted())
                        .child(line)
                }))
            })
    });

    let said = row.text.clone();

    div()
        .debug_selector(move || format!("enable-card-row:{said}"))
        .flex()
        .flex_row()
        .items_start()
        .gap(tokens::SPACE_SM)
        .child(
            svg()
                .path(row.icon)
                .size(px(14.))
                .mt(px(1.))
                .flex_none()
                .text_color(tint),
        )
        .child(
            div()
                .min_w_0()
                .flex_1()
                .flex()
                .flex_col()
                .child(
                    div()
                        .text_xs()
                        .font_weight(FontWeight::MEDIUM)
                        .text_color(palette::text_bright())
                        .child(row.text),
                )
                .children(row.note.map(|note| {
                    div()
                        .text_xs()
                        .text_color(palette::text_muted())
                        .child(note)
                }))
                .children(detail)
                .children(row.sends.map(sends_view)),
        )
}

fn sends_view(sends: SharedString) -> Div {
    div()
        .flex()
        .flex_row()
        .items_start()
        .gap(tokens::SPACE_XS)
        .pt(tokens::SPACE_XS)
        .child(
            svg()
                .path(icons::UPLOAD)
                .size(px(12.))
                .mt(px(1.))
                .flex_none()
                .text_color(palette::text_muted()),
        )
        .child(
            div()
                .min_w_0()
                .flex_1()
                .text_xs()
                .text_color(palette::text())
                .child(sends),
        )
}

/// Which of rox's playlist edits reach the service, in the order the Playlists panel offers them.
/// The rox commands a declared panel's preset could run, by the labels the Keymap page gives
/// them. The walk reads every string, key or value, so it holds for any panel's config shape.
/// The plugin's own actions are left out: the card lists those already, and the manifest check
/// refuses another plugin's.
fn panel_commands(preset: &serde_json::Value) -> Vec<String> {
    fn note(text: &str, found: &mut Vec<String>) {
        let text = text.trim();
        let (id, _) = crate::keymap::split(text);
        if id == rox_plugins::manifest::RUN_PLUGIN_ACTION || !crate::keymap::dispatches(text) {
            return;
        }

        // A layout's or a view's name in the label is the plugin's text.
        let label = plain(&crate::keymap::action_label(text), NAME_MAX, false);
        if !found.contains(&label) {
            found.push(label);
        }
    }

    fn walk(value: &serde_json::Value, found: &mut Vec<String>) {
        match value {
            serde_json::Value::String(text) => note(text, found),

            serde_json::Value::Array(items) => {
                for item in items {
                    walk(item, found);
                }
            }

            serde_json::Value::Object(map) => {
                for (key, item) in map {
                    note(key, found);
                    walk(item, found);
                }
            }

            _ => {}
        }
    }

    let mut found = Vec::new();
    walk(preset, &mut found);
    found
}

fn playlists_note(playlists: rox_plugins::manifest::PlaylistsDecl) -> SharedString {
    let edits: Vec<SharedString> = [
        (playlists.create, "settings-plugins-card-playlists-create"),
        (playlists.rename, "settings-plugins-card-playlists-rename"),
        (playlists.items, "settings-plugins-card-playlists-items"),
        (playlists.delete, "settings-plugins-card-playlists-delete"),
    ]
    .into_iter()
    .filter(|(allowed, _)| *allowed)
    .map(|(_, key)| rox_i18n::t!(key))
    .collect();

    if edits.is_empty() {
        return rox_i18n::t!("settings-plugins-card-adds-playlists-note-read-only");
    }

    rox_i18n::t!(
        "settings-plugins-card-adds-playlists-note",
        edits = edits.join(", ")
    )
}

#[cfg(test)]
pub(crate) mod tests;
