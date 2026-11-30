//! The enable card (ADR 30, ADR 37): what a package is and what it's given,
//! read out before it runs for the first time or again after it changed.
//! Switching a package on is the approving act, and this card is the one
//! dialog in front of it. The Plugins and Renderers settings pages and the
//! backdrop's picker raise it over the settings window, and a canvas or a
//! Renderer panel raises the same card over its own window when a renderer
//! that isn't ready is picked there.
//!
//! Only [`EnableCard::accept`] approves, and only a Switch On press on a card
//! calls it. Building a card approves nothing.
//!
//! The words come from a [`Model`] the view draws in [`ORDER`]: the package
//! and what it's for, what changed since the last yes, the package's own
//! description, how it runs with each ask past the sandbox, then what it
//! will have access to or what it adds. A renderer's tier (ADR 38), or a
//! plugin's when it asks for one (ADR 39), sets the banner's tone, and the
//! approval records exactly that tier. Only detail is
//! ever folded away. Every grant and every ask is a row of its own, shown
//! open.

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
use rox_plugins::Loaded;
use rox_plugins::manifest::{Manifest, ProviderDomain};
use rox_plugins::sandbox::{Folder, Tier, Unavailable};
use rox_plugins::shown::{DESCRIPTION_MAX, NAME_MAX, VERSION_MAX, plain};
use rox_services::plugins::{self as host, Change, Grant, Since};

/// How wide the card asks to be on every host. A host caps it at its own
/// window, so a small window gets a narrower card.
pub(crate) const WIDTH: f32 = 560.;

/// Past this many hosts, a host list folds behind its count.
const HOSTS_OPEN: usize = 5;

/// Past this many characters, or this many lines, the description folds to
/// [`DESCRIPTION_LINES`] behind More.
const DESCRIPTION_FOLD: usize = 160;
const DESCRIPTION_LINES: usize = 3;

/// How tall an unfolded description grows before it scrolls inside itself,
/// so the banner under it stays on the card.
const DESCRIPTION_OPEN_H: f32 = 160.;

/// What the confirm reads out. The package and what changed are read once,
/// when the switch is pressed, and the words are made at each render so the
/// card follows a language switch while it's up.
pub(crate) struct EnableCard {
    pub(crate) name: String,
    /// The folder as scanned when the card opened: its hash is what gets
    /// approved, not whatever is on disk by the time Switch On is pressed.
    folder: Loaded,
    manifest: Manifest,
    /// What moved since the last approval. None for a first one.
    since: Option<Since>,
    /// The grants the last approval had that the manifest no longer asks
    /// for.
    dropped: Vec<Grant>,
    /// The grants the last approval had, to tell a new ask from a changed one.
    had: Vec<Grant>,
    /// What a renderer, or a plugin that asks for the sandbox or for
    /// unconfined, runs as here, read when the card opened: what Switch On
    /// approves. None for a plugin that asks for neither.
    tier: Option<Tier>,
    /// The tier its last approval recorded, when it recorded one.
    approved_tier: Option<String>,
    /// Which details are unfolded. Only detail folds, never a grant.
    open: Rc<Open>,
}

#[derive(Default)]
struct Open {
    description: Cell<bool>,
    signals: Cell<bool>,
}

/// How strongly the banner reads, from what the package can do here and
/// never from who made it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Tone {
    /// Sandboxed, asking for nothing past it, on a kernel that holds it all.
    Calm,
    /// Sandboxed, with asks past it or gaps this kernel can't close.
    Caution,
    /// Nothing confines it: a plugin, an unconfined renderer, or a system
    /// rox can't sandbox.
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

/// Why rox can't sandbox a package on this system, as the banner's second
/// line says it. The Catalog says it in the same words.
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
    }
}

/// Whether a change list's item is asked for, given up, or moved.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Mark {
    New,
    Removed,
    Changed,
}

/// The card's parts, top to bottom.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Part {
    /// The title, the kind, the byline and what it's for.
    Head,
    /// What changed since the last approval.
    Why,
    /// The package's own words.
    Description,
    /// The package's screenshots.
    Previews,
    /// The banner: how it runs, with its asks and this system's gaps.
    Runs,
    /// What it will have access to or adds, and the programs it uses.
    Sections,
}

/// The order every host draws the card in. What the package is comes
/// first, then the change list on a re-ask, since that's the news to
/// someone who said yes before. The package's own words come before rox's
/// banner, set apart so they never read as rox's.
pub(crate) const ORDER: [Part; 6] = [
    Part::Head,
    Part::Why,
    Part::Description,
    Part::Previews,
    Part::Runs,
    Part::Sections,
];

/// The card's words, built without a window.
pub(crate) struct Model {
    pub(crate) title: SharedString,
    /// Renderer, or Plugin with what it declares.
    pub(crate) kind: SharedString,
    pub(crate) byline: SharedString,
    /// What it's for, in rox's words. None for a plugin, whose kind and
    /// sections say it.
    pub(crate) purpose: Option<SharedString>,
    /// Why the card is up again. Empty on a first approval.
    pub(crate) why: Vec<Item>,
    /// The package's own words, cleaned and capped.
    pub(crate) description: Option<SharedString>,
    pub(crate) runs: Runs,
    /// What it will have access to, or what it adds to rox, then the
    /// programs it uses. A section with no rows isn't here.
    pub(crate) sections: Vec<Section>,
}

pub(crate) struct Item {
    pub(crate) mark: Option<Mark>,
    pub(crate) text: SharedString,
}

/// How it runs: the banner, each ask past the sandbox, and each thing this
/// system's kernel can't stop.
pub(crate) struct Runs {
    pub(crate) tone: Tone,
    /// The first is the banner's sentence. Any after it add to it.
    pub(crate) lines: Vec<SharedString>,
    pub(crate) asks: Option<Section>,
    pub(crate) gaps: Option<Section>,
}

pub(crate) struct Section {
    /// What the rows are, like "It will have access to".
    pub(crate) heading: SharedString,
    pub(crate) rows: Vec<Row>,
}

pub(crate) struct Row {
    pub(crate) icon: &'static str,
    /// The grant the row states, when it states one. Only the tests read
    /// it, to hold every grant to a row of its own whatever the words say.
    #[cfg_attr(not(test), expect(dead_code))]
    pub(crate) grant: Option<Grant>,
    /// The statement, leading with the thing. Always rox's words.
    pub(crate) text: SharedString,
    /// What it means exactly, where that needs saying. Package text, like
    /// a label or a program's name, only ever goes here.
    pub(crate) note: Option<SharedString>,
    /// Detail, folded until it's opened. The text and note always show.
    pub(crate) detail: Option<Detail>,
    /// Under a network ask: what the package could send to what it reaches.
    pub(crate) sends: Option<SharedString>,
}

pub(crate) struct Detail {
    /// What the fold says while it's shut, like "5 signals".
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
    /// None when there's nothing under the heading.
    fn of(heading: SharedString, rows: Vec<Row>) -> Option<Section> {
        (!rows.is_empty()).then_some(Section { heading, rows })
    }
}

impl EnableCard {
    pub(crate) fn of(folder: Loaded, record: Option<&PluginRecord>) -> Option<EnableCard> {
        let tier = folder
            .manifest
            .as_ref()?
            .capabilities
            .renderer
            .as_ref()
            .map(|cap| rox_services::renderers::tier(&folder, cap))
            .or_else(|| rox_services::renderers::plugin_tier(&folder));

        EnableCard::with_tier(folder, record, tier)
    }

    /// The card with the tier given rather than read off this system, for
    /// `rox --check`, which words a package for a system other than the one
    /// it runs on. Approving goes through [`accept`](Self::accept) as ever.
    pub(crate) fn with_tier(
        folder: Loaded,
        record: Option<&PluginRecord>,
        tier: Option<Tier>,
    ) -> Option<EnableCard> {
        let manifest = folder.manifest.clone()?;

        // Only a re-approval has something to diff against.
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

    /// The card for renderer `id` as the plugins folder holds it now, with
    /// its record's last approval to diff against. None when no loadable
    /// renderer has the id.
    pub(crate) fn for_renderer(id: &str) -> Option<EnableCard> {
        let folder = host::loaded()
            .into_iter()
            .find(|folder| folder.id == id && folder.runs() && host::is_renderer(folder))?;
        let records = Settings::load().accounts.plugins;
        let record = records.iter().find(|record| record.id == id);

        EnableCard::of(folder, record)
    }

    /// [`for_renderer`](Self::for_renderer) for any package, plugin or
    /// renderer.
    pub(crate) fn for_package(id: &str) -> Option<EnableCard> {
        let folder = host::loaded()
            .into_iter()
            .find(|folder| folder.id == id && folder.runs())?;
        let records = Settings::load().accounts.plugins;
        let record = records.iter().find(|record| record.id == id);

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

    /// Anything past the calm tier: Enter backs out, Cancel takes the
    /// accent and Switch On takes a click, as on a destructive confirm.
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

    /// Whether a grant is worth a row: the asks past the sandbox mean
    /// nothing to a renderer that runs outside it.
    fn says(&self, grant: Grant) -> bool {
        !is_ask(grant) || self.tier.as_ref().is_some_and(Tier::sandboxed)
    }

    pub(crate) fn model(&self) -> Model {
        let renderer = self.manifest.is_renderer();

        // Outside the sandbox it reaches everything the banner says, so its
        // rows can't read as the whole of what it can reach.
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

        // The pickers list a renderer by its label, so the card names it too
        // when it isn't the name.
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

    /// Why the card is up again, with what moved in a list. Empty on a
    /// first approval.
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

        // The same files, approved for another tier than this system gives
        // them now, or for an interpreter at another path. A declared change
        // already says why the tier moved.
        let moved = match (&self.approved_tier, &self.tier) {
            (Some(was), Some(now)) if !declared && *was != now.key() => Some(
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

        // Approved when a plugin that asked for nothing ran with the user's
        // permissions, and sandboxed now (ADR 39).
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
            // Other signals or folders than it asked for before is a change
            // to a grant it had.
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

    /// How it runs, with each ask past the sandbox as a row of its own.
    /// Only what this system enforces is promised: an older kernel's gaps
    /// get a row each.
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
            Tier::Sandboxed { interpreter, .. } => vec![
                match asks_past(tier) || !interpreter.is_empty() {
                    true => rox_i18n::t!("settings-plugins-card-sandboxed-asks"),
                    false => rox_i18n::t!("settings-plugins-card-sandboxed"),
                },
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
            // The paths themselves, since only they say whose program it is.
            if !interpreter.is_empty() {
                let paths: Vec<String> = interpreter
                    .iter()
                    .map(|path| path.display().to_string())
                    .collect();
                // One that declares programs may have them in the list too,
                // so the line names programs, the interpreter among them.
                let key = match self.manifest.programs.is_empty() {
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
        }

        Runs {
            tone: self.tone(),
            lines,
            asks: Section::of(rox_i18n::t!("settings-plugins-card-asks"), asks),
            gaps: Section::of(rox_i18n::t!("settings-plugins-card-gaps"), gaps),
        }
    }

    /// What rox sends a renderer, from the grants the host hands it, so the
    /// card can't promise less than it gets.
    fn access_rows(&self) -> Vec<Row> {
        host::grants(&self.manifest)
            .into_iter()
            .filter(|grant| !is_ask(*grant))
            .map(|grant| self.grant_row(grant))
            .collect()
    }

    /// A grant as its row. A new grant needs an arm here, and the compiler
    /// asks for one in [`grant_name`] too.
    fn grant_row(&self, grant: Grant) -> Row {
        let t = |key: &str| Some(rox_i18n::t!(key));
        let read_only = || t("settings-plugins-card-ask-read-note");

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
                None,
            ),
            Grant::Network => (
                icons::GLOBE,
                rox_i18n::t!("settings-plugins-card-ask-network"),
                t("settings-plugins-card-ask-network-note"),
            ),
            // Each host as the manifest wrote it, with what it means where
            // that isn't a plain name over HTTPS.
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
            // The folders themselves, in the row: they're the ask.
            Grant::ReadFolders => (
                icons::FOLDER,
                rox_i18n::t!(
                    "settings-plugins-card-ask-folders",
                    folders = folder_list(&self.manifest)
                ),
                read_only(),
            ),
            // The fields' titles are the package's words, so they're the
            // note; the folder itself is the user's, set on the Plugins page.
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
            // A long list folds behind its count, which always shows.
            Grant::Hosts => {
                let hosts = host_lines(&self.manifest);
                (hosts.len() > HOSTS_OPEN).then(|| Detail {
                    summary: rox_i18n::t!("settings-plugins-card-hosts-count", count = hosts.len()),
                    lines: hosts,
                })
            }
            _ => None,
        };

        // Where the kernel can't give it a network of its own, a host list
        // reaches any computer, as the gap row says.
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

    /// What a plugin adds to rox, from what its manifest declares. The
    /// package's own labels and names go in the notes.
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

    /// The programs its manifest names, as found on this computer or not.
    /// The list informs and grants nothing.
    fn program_rows(&self) -> Vec<Row> {
        self.folder
            .programs
            .iter()
            .map(|(program, found)| {
                Row::new(
                    icons::SQUARE_TERMINAL,
                    rox_i18n::t!(match found {
                        true => "settings-plugins-card-program-found",
                        false => "settings-plugins-card-program-missing",
                    }),
                    Some(plain(program, NAME_MAX, false).into()),
                )
            })
            .collect()
    }

    /// The card's words, in [`ORDER`]. The head, the change list, the
    /// description and the banner stay put and the sections scroll, so a
    /// long card never pushes the buttons or the banner out of view.
    pub(crate) fn body(&self) -> Div {
        div().flex().flex_col().min_h_0().child(CardView {
            model: self.model(),
            open: self.open.clone(),
            previews: crate::previews::Strip::new(crate::previews::Set::of_plugin(&self.folder)),
        })
    }

    /// Switch On's press: approves exactly the files the card read out and
    /// switches the package on, as the settings switch does. Never called
    /// but from that press.
    pub(crate) fn accept(self, cx: &mut App) {
        let tier = self.tier.as_ref().map(Tier::key);
        host::approve_as(&self.folder, tier, cx);
    }
}

/// The asks a sandboxed package makes past its package, its own folders
/// and, for a renderer, the GPU. They go under the banner; every other
/// grant is something rox sends.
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

/// Whether a sandboxed tier asks for anything past its own folders.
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

/// What a package with the network can reach.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Reach {
    /// The computers its host list names, held there by the proxy.
    Listed,
    Any,
}

/// Something rox hands a package, or lets it read, that it could pass on
/// to what it reaches. Each traces to a call or a grant in the host, which
/// the tests hold the manifest kinds to.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum Given {
    /// Every folder in the library, read.
    Library,
    /// The user's standard folders it reads, as the card names them.
    Folders {
        names: String,
        count: usize,
    },
    /// The folder set in one of its config fields, read.
    Picked,
    /// Its config in `hello`. `secret` when a field is a password field.
    Settings {
        secret: bool,
    },
    /// A source's browse, search, open, sync and flags calls, and the
    /// artist and title of an Unknown row played from it.
    Browsing,
    /// What the user fills in for an action that declares params.
    ActionParams,
    /// `provider.lyrics`, while its Lyrics switch is on.
    Lyrics,
    /// `provider.metadata`, while its Tag Lookup switch is on.
    Tags,
    /// `provider.artist`, while its Artist Info switch is on.
    Artists,
    Cover,
    /// The signals line, with the playing position.
    Signals,
    Spectrum,
    Palette,
    Pointer,
    /// The paths of its data, home or cache folders, under the user's.
    Paths,
}

/// What rox hands a package by its manifest, most revealing first: what it
/// reads, then what the user types or does, then what a renderer is sent.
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

    // A renderer has no config: its settings are values picked from the
    // choices it declared.
    let fields = manifest.config_schema["properties"].as_object();
    if !manifest.is_renderer() && fields.is_some_and(|fields| !fields.is_empty()) {
        let secret = fields
            .into_iter()
            .flatten()
            .any(|(_, field)| field["format"] == "password");
        given.push(Given::Settings { secret });
    }

    if let Some(source) = &caps.source {
        given.push(Given::Browsing);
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

/// The one line under a network ask, a plugin's or a renderer's: what it
/// could send to what it reaches, from what it's given.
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
            Given::Browsing => rox_i18n::t!("settings-plugins-card-sends-browsing"),
            Given::ActionParams => rox_i18n::t!("settings-plugins-card-sends-action-params"),
            Given::Lyrics => rox_i18n::t!("settings-plugins-card-sends-lyrics"),
            Given::Tags => rox_i18n::t!("settings-plugins-card-sends-tags"),
            Given::Artists => rox_i18n::t!("settings-plugins-card-sends-artists"),
            Given::Cover => rox_i18n::t!("settings-plugins-card-sends-cover"),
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

/// Each host a plugin's manifest lists, worded for the card: as written,
/// then what it means when it's a wildcard, plain HTTP or a computer on the
/// user's own network.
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

/// The titles of the config fields whose folder a plugin asks to read.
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

/// A tier key with its interpreter's paths left out, the `run:` words a
/// [`Tier::key`] puts between its reads and its gaps.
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

/// A grant's two or three words, as the change list names it.
fn grant_name(grant: Grant) -> SharedString {
    rox_i18n::t!(match grant {
        Grant::MusicSignals => "settings-plugins-card-grant-signals",
        Grant::Pointer => "settings-plugins-card-grant-pointer",
        Grant::WantedSignals => "settings-plugins-card-grant-wanted",
        Grant::Palette => "settings-plugins-card-grant-palette",
        Grant::Cover => "settings-plugins-card-grant-cover",
        Grant::Spectrum => "settings-plugins-card-grant-spectrum",
        Grant::Network => "settings-plugins-card-grant-network",
        Grant::ReadLibrary => "settings-plugins-card-grant-library",
        Grant::ReadFolders => "settings-plugins-card-grant-folders",
        Grant::Hosts => "settings-plugins-card-grant-hosts",
        Grant::PickedFolder => "settings-plugins-card-grant-picked",
    })
}

/// The user's folders a package asks to read, past the library, named as
/// the card names them.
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

/// The signals a renderer asks for, worded as the pool would list them
/// once added. The names are the renderer's, capped and plain by the
/// manifest check.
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

/// A provider domain as the card and the change lines name it, mid-sentence.
fn domain_name(domain: ProviderDomain) -> SharedString {
    match domain {
        ProviderDomain::Lyrics => rox_i18n::t!("settings-plugins-domain-lyrics"),
        ProviderDomain::Metadata => rox_i18n::t!("settings-plugins-domain-metadata"),
        ProviderDomain::Artist => rox_i18n::t!("settings-plugins-domain-artist"),
    }
}

// ── The view ──

/// The model drawn. A component, so it can read which view hosts it and
/// redraw that view when a fold opens, whichever window it's raised in.
#[derive(IntoElement)]
struct CardView {
    model: Model,
    open: Rc<Open>,
    /// The package's own screenshots, after its description.
    previews: Option<crate::previews::Strip>,
}

impl RenderOnce for CardView {
    fn render(self, window: &mut Window, _cx: &mut App) -> impl IntoElement {
        let host = window.current_view();
        let Model {
            title,
            kind,
            byline,
            purpose,
            why,
            description,
            runs,
            sections,
        } = self.model;
        let open = self.open;
        let previews = self.previews;

        let mut card = div().flex().flex_col().min_h_0().gap(tokens::SPACE_MD);
        let mut head = Some((title, kind, byline, purpose));
        let mut why = Some(why);
        let mut description = description;
        let mut previews = previews;
        let mut runs = Some(runs);
        let mut sections = Some(sections);

        for part in ORDER {
            let drawn: Option<AnyElement> = match part {
                Part::Head => head.take().map(|(title, kind, byline, purpose)| {
                    head_view(title, kind, byline, purpose).into_any_element()
                }),
                Part::Why => why
                    .take()
                    .filter(|items| !items.is_empty())
                    .map(|items| why_view(items).into_any_element()),
                Part::Description => description
                    .take()
                    .map(|text| description_view(text, &open, host).into_any_element()),
                Part::Previews => previews.take().map(IntoElement::into_any_element),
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

/// The title with its kind, the byline, and what a renderer is for.
fn head_view(
    title: SharedString,
    kind: SharedString,
    byline: SharedString,
    purpose: Option<SharedString>,
) -> Div {
    div()
        .flex_none()
        .flex()
        .flex_col()
        .gap(tokens::SPACE_XS)
        .child(
            div()
                .flex()
                .flex_row()
                .flex_wrap()
                .items_center()
                .gap(tokens::SPACE_SM)
                .child(
                    div()
                        .min_w_0()
                        .font_weight(FontWeight::SEMIBOLD)
                        .text_color(palette::text_bright())
                        .child(title),
                )
                .child(chip(kind, palette::text_muted(), palette::bg_control())),
        )
        .child(
            div()
                .text_xs()
                .text_color(palette::text_faint())
                .child(byline),
        )
        .children(purpose.map(|purpose| div().text_xs().text_color(palette::text()).child(purpose)))
}

/// Why the card is up again, with what moved marked.
fn why_view(items: Vec<Item>) -> Div {
    let accent = palette::accent();

    div()
        .flex_none()
        .flex()
        .flex_col()
        .gap(tokens::SPACE_XS)
        .p(tokens::SPACE_SM)
        .pl(tokens::SPACE_MD)
        .rounded(tokens::RADIUS)
        .bg(palette::alpha(accent, 0x1c))
        .border_l(px(2.))
        .border_color(accent)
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

/// A workspace's or an object's description on its apply or place card, set
/// apart as the enable card sets a package's: under the caption that says
/// whose words they are, muted and italic, scrolling past a few lines so
/// the card's buttons stay on screen.
pub(crate) fn authors_words(text: SharedString, id: &'static str) -> Div {
    div()
        .flex_none()
        .flex()
        .flex_col()
        .items_start()
        .gap(tokens::SPACE_XS)
        .pl(tokens::SPACE_SM)
        .border_l(px(2.))
        .border_color(palette::border_light())
        .child(
            div()
                .text_xs()
                .text_color(palette::text_faint())
                .child(rox_i18n::t!("settings-plugins-card-description")),
        )
        .child(
            div()
                .id(id)
                .w_full()
                .text_xs()
                .italic()
                .text_color(palette::text_muted())
                .max_h(px(DESCRIPTION_OPEN_H))
                .overflow_y_scroll()
                .child(text),
        )
}

/// The package's own words, under a caption that says whose they are, in
/// a muted italic with no icon, tone or weight, so nothing in them reads as
/// rox's banner or a row. Unfolded, a long one scrolls inside itself.
fn description_view(text: SharedString, open: &Rc<Open>, host: EntityId) -> Div {
    let folds = text.chars().count() > DESCRIPTION_FOLD || text.lines().count() > DESCRIPTION_LINES;
    let shown = open.description.get();

    let toggle = folds.then(|| {
        let open = open.clone();
        settings_ui::small_button(
            match shown {
                true => rox_i18n::t!("settings-plugins-card-less"),
                false => rox_i18n::t!("settings-plugins-card-more"),
            },
            match shown {
                true => icons::CHEVRON_UP,
                false => icons::CHEVRON_DOWN,
            },
            false,
            move |_, window, cx| {
                open.description.set(!open.description.get());
                cx.notify(host);
                window.refresh();
            },
        )
        .keyed("enable-card-description")
    });

    let text: SharedString = match folds && !shown {
        true => folded(&text).into(),
        false => text,
    };

    let words = div()
        .id("enable-card-description-text")
        .w_full()
        .text_xs()
        .italic()
        .text_color(palette::text_muted())
        .map(|d| match (folds, shown) {
            (true, true) => d.max_h(px(DESCRIPTION_OPEN_H)).overflow_y_scroll(),
            _ => d,
        })
        .child(text);

    div()
        .flex_none()
        .flex()
        .flex_col()
        .items_start()
        .gap(tokens::SPACE_XS)
        .pl(tokens::SPACE_SM)
        .border_l(px(2.))
        .border_color(palette::border_light())
        .child(
            div()
                .text_xs()
                .text_color(palette::text_faint())
                .child(rox_i18n::t!("settings-plugins-card-description")),
        )
        .child(words)
        .children(toggle)
}

/// A folded description: its first lines, cut to [`DESCRIPTION_FOLD`]
/// characters, always ending in "..." since more follows. gpui's own clamp
/// measures the ellipsis against unwrapped width and then drops the wrapped
/// line it landed on, which left the fold cut mid-word with no ellipsis.
fn folded(text: &str) -> String {
    let head = text
        .lines()
        .take(DESCRIPTION_LINES)
        .collect::<Vec<_>>()
        .join("\n");
    let cut = plain(&head, DESCRIPTION_FOLD, true);

    match cut.ends_with("...") {
        true => cut,
        false => format!("{}...", cut.trim_end()),
    }
}

/// The banner: how it runs, in a tone that says how much it can reach, with
/// each ask and each gap as its own row under a heading of its own.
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
        .p(tokens::SPACE_SM)
        .pl(tokens::SPACE_MD)
        .rounded(tokens::RADIUS)
        .bg(palette::alpha(color, if strong { 0x30 } else { 0x1c }))
        .map(|d| match strong {
            true => d.border_1().border_color(color),
            false => d.border_l(px(2.)).border_color(color),
        })
        .child(sentence)
        .children(
            [runs.asks, runs.gaps]
                .into_iter()
                .flatten()
                .map(|section| section_view(section, color, open, host)),
        )
}

/// The sections after the banner, which scroll when the card runs long.
fn sections_view(sections: Vec<Section>, open: &Rc<Open>, host: EntityId) -> impl IntoElement {
    div()
        .id("enable-card-list")
        .min_h_0()
        .overflow_y_scroll()
        .flex()
        .flex_col()
        .gap(tokens::SPACE_MD)
        .children(
            sections
                .into_iter()
                .map(|section| section_view(section, palette::text_muted(), open, host)),
        )
}

/// A heading that says what its rows are, then the rows.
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

/// A row: its icon, the statement, and what it means exactly. Detail
/// folds under it; the row itself never does.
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

    div()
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

/// The line under a network ask: what it could send there.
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

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::{Value, json};

    #[test]
    fn a_folded_description_always_ends_in_an_ellipsis() {
        // One long paragraph is cut at the fold's length, with the mark.
        let long = "word ".repeat(80);
        let cut = folded(long.trim());
        assert!(cut.ends_with("..."), "{cut}");
        assert!(cut.chars().count() <= DESCRIPTION_FOLD + 3, "{cut}");

        // Short lines past the fold's count keep the first ones, marked too.
        let lines = "one\ntwo\nthree\nfour";
        assert_eq!(folded(lines), "one\ntwo\nthree...");
    }

    fn folder(programs: &[(&str, bool)]) -> Loaded {
        let manifest = rox_plugins::manifest::parse(
            r#"{ "id": "tones", "name": "Tones", "version": "1", "api": 1,
                 "entry": { "native": { "linux-x86_64": "a" } } }"#,
        )
        .unwrap();

        Loaded {
            id: "tones".into(),
            dir: "/plugins/tones".into(),
            origin: rox_plugins::Origin::Folder,
            kind: manifest.kind(),
            manifest: Some(manifest),
            document: Value::Null,
            hash: "beef".into(),
            programs: programs
                .iter()
                .map(|(program, found)| (program.to_string(), *found))
                .collect(),
            error: None,
            icon: None,
            action_icons: Vec::new(),
        }
    }

    fn with_document(mut loaded: Loaded, document: Value) -> Loaded {
        let manifest = rox_plugins::manifest::parse(&document.to_string()).unwrap();
        loaded.kind = manifest.kind();
        loaded.manifest = Some(manifest);
        loaded.document = document;
        loaded
    }

    fn plugin_with(capabilities: Value) -> Loaded {
        with_document(
            folder(&[("fetcher", true), ("ffmpeg", false)]),
            json!({
                "id": "tones", "name": "Tones", "version": "1", "api": 1,
                "entry": { "native": { "linux-x86_64": "a" } },
                "capabilities": capabilities,
            }),
        )
    }

    fn renderer_with(capabilities: Value) -> Loaded {
        with_document(
            folder(&[]),
            json!({
                "id": "bars", "name": "Bars", "version": "2", "api": 1,
                "meta": { "author": "rox" },
                "entry": { "script": { "path": "draw.py", "interpreter": "python3" } },
                "capabilities": { "renderer": capabilities },
            }),
        )
    }

    fn record(hash: &str, approved: Value) -> PluginRecord {
        PluginRecord {
            id: "bars".into(),
            enabled: true,
            hash: hash.into(),
            approved_manifest: approved,
            ..Default::default()
        }
    }

    fn sandboxed(network: bool, folders: Vec<Folder>, abi: u32) -> Tier {
        Tier::Sandboxed {
            network,
            hosts: Vec::new(),
            folders,
            picked: Vec::new(),
            interpreter: Vec::new(),
            gaps: rox_plugins::sandbox::Gaps::of_abi(abi),
        }
    }

    /// The card with its tier set, since the one this machine gives
    /// depends on its kernel.
    fn card(loaded: Loaded, record: Option<&PluginRecord>, tier: Option<Tier>) -> EnableCard {
        let mut card = EnableCard::of(loaded, record).unwrap();
        if card.tier.is_some() {
            card.tier = tier;
        }
        card
    }

    fn asks(model: &Model) -> &[Row] {
        rows(&model.runs.asks)
    }

    fn gaps(model: &Model) -> &[Row] {
        rows(&model.runs.gaps)
    }

    /// The first section's rows: what a renderer will have access to, or
    /// what a plugin adds.
    fn access(model: &Model) -> &[Row] {
        match model.sections.first() {
            Some(section) => &section.rows,
            None => &[],
        }
    }

    fn grants_of(rows: &[Row]) -> Vec<Grant> {
        rows.iter().filter_map(|row| row.grant).collect()
    }

    fn texts(rows: &[Row]) -> Vec<&str> {
        rows.iter().map(|row| row.text.as_ref()).collect()
    }

    fn headings(model: &Model) -> Vec<SharedString> {
        model.sections.iter().map(|s| s.heading.clone()).collect()
    }

    fn text(text: &Option<SharedString>) -> Option<&str> {
        text.as_ref().map(|text| text.as_ref())
    }

    fn rows(section: &Option<Section>) -> &[Row] {
        match section {
            Some(section) => &section.rows,
            None => &[],
        }
    }

    /// Every word the card says, rox's and the package's.
    fn words(model: &Model) -> Vec<String> {
        let row_words = |row: &Row| {
            let mut words = vec![row.text.to_string()];
            words.extend(row.note.iter().map(ToString::to_string));
            words.extend(row.detail.iter().flat_map(|d| {
                std::iter::once(d.summary.to_string())
                    .chain(d.lines.iter().map(ToString::to_string))
            }));
            words
        };

        let mut words: Vec<String> = [&model.title, &model.kind, &model.byline]
            .into_iter()
            .chain(&model.purpose)
            .chain(&model.description)
            .chain(&model.runs.lines)
            .chain(model.why.iter().map(|item| &item.text))
            .map(ToString::to_string)
            .collect();
        for row in rows(&model.runs.asks).iter().chain(rows(&model.runs.gaps)) {
            words.extend(row_words(row));
        }
        for section in &model.sections {
            words.push(section.heading.to_string());
            words.extend(section.rows.iter().flat_map(row_words));
        }
        words
    }

    fn everything() -> Value {
        json!({
            "label": "Bars", "palette": true, "cover": true, "spectrum": true,
            "signals": [
                { "kind": "band", "low": 30, "high": 120, "name": "Kick" },
                { "kind": "level" },
            ],
            "access": { "network": true, "read": ["library", "pictures", "videos"] },
        })
    }

    #[test]
    fn every_grant_is_a_row_of_its_own() {
        rox_i18n::pin_thread_locale(rox_i18n::SOURCE_LOCALE);
        let loaded = renderer_with(everything());
        let grants = host::grants(loaded.manifest.as_ref().unwrap());
        let tier = sandboxed(
            true,
            vec![Folder::Library, Folder::Pictures, Folder::Videos],
            7,
        );
        let model = card(loaded, None, Some(tier)).model();

        assert_eq!(grants.len(), 9, "{grants:?}");
        for grant in &grants {
            let rows = match is_ask(*grant) {
                true => asks(&model),
                false => access(&model),
            };
            assert_eq!(
                grants_of(rows).iter().filter(|g| *g == grant).count(),
                1,
                "{grant:?} has no row of its own: {:?}",
                texts(rows)
            );
        }

        // Nothing but the grants under the heading, and each says something.
        assert_eq!(access(&model).len(), 6);
        assert!(access(&model).iter().all(|row| row.grant.is_some()));
        assert!(
            asks(&model)
                .iter()
                .chain(access(&model))
                .all(|row| !row.text.is_empty())
        );
        assert!(model.why.is_empty(), "a first approval says nothing moved");
    }

    #[test]
    fn an_ask_is_never_folded() {
        rox_i18n::pin_thread_locale(rox_i18n::SOURCE_LOCALE);
        let mut tier = sandboxed(
            true,
            vec![Folder::Library, Folder::Pictures, Folder::Videos],
            2,
        );
        if let Tier::Sandboxed { interpreter, .. } = &mut tier {
            interpreter.push("/home/u/.pyenv/versions/3.12.1/bin".into());
        }
        let model = card(renderer_with(everything()), None, Some(tier)).model();

        // Network, the library, the folders and the interpreter; then the
        // two things this kernel can't stop, under their own heading.
        assert_eq!(asks(&model).len(), 4, "{:?}", texts(asks(&model)));
        assert_eq!(gaps(&model).len(), 2, "{:?}", texts(gaps(&model)));
        assert!(
            asks(&model)
                .iter()
                .chain(gaps(&model))
                .all(|row| row.detail.is_none())
        );

        assert!(
            texts(asks(&model))
                .iter()
                .any(|text| text.contains("Pictures, Videos")),
            "{:?}",
            texts(asks(&model))
        );
        let notes: Vec<&str> = asks(&model)
            .iter()
            .filter_map(|row| text(&row.note))
            .collect();
        assert!(
            notes
                .iter()
                .any(|note| note.contains("/home/u/.pyenv/versions/3.12.1/bin")),
            "{notes:?}"
        );

        // Only the list of signals folds, under a row that says it's asked.
        let folded: Vec<&Row> = access(&model)
            .iter()
            .filter(|row| row.detail.is_some())
            .collect();
        assert_eq!(folded.len(), 1);
        assert_eq!(folded[0].grant, Some(Grant::WantedSignals));
        let detail = folded[0].detail.as_ref().unwrap();
        assert_eq!(detail.summary, "2 signals");
        assert_eq!(detail.lines.len(), 2);
    }

    #[test]
    fn each_tier_has_its_tone() {
        rox_i18n::pin_thread_locale(rox_i18n::SOURCE_LOCALE);
        let bare = renderer_with(json!({ "label": "Bars" }));
        let tone = |tier: Tier| card(bare.clone(), None, Some(tier)).model().runs.tone;

        assert_eq!(tone(sandboxed(false, Vec::new(), 7)), Tone::Calm);
        assert_eq!(tone(sandboxed(true, Vec::new(), 7)), Tone::Caution);
        assert_eq!(
            tone(sandboxed(false, vec![Folder::Music], 7)),
            Tone::Caution
        );
        // An older kernel's gaps are worth the caution with nothing asked.
        assert_eq!(tone(sandboxed(false, Vec::new(), 5)), Tone::Caution);
        assert_eq!(tone(Tier::Unconfined), Tone::Strong);
        for why in [
            Unavailable::Platform,
            Unavailable::NoLandlock,
            Unavailable::LandlockOff,
            Unavailable::NoSeccomp,
            Unavailable::Failed("EPERM".into()),
        ] {
            assert_eq!(tone(Tier::Permissions(why)), Tone::Strong);
        }

        let plugin = card(
            plugin_with(json!({ "providers": { "lyrics": true } })),
            None,
            None,
        );
        assert_eq!(plugin.model().runs.tone, Tone::Strong);
        assert!(plugin.cautious());

        // What it can't reach comes first.
        let calm = card(bare.clone(), None, Some(sandboxed(false, Vec::new(), 7)));
        assert!(!calm.cautious());
        assert_eq!(
            calm.model().runs.lines,
            [
                SharedString::from("Sandboxed: it can't read your files or use the network."),
                SharedString::from("It can use the graphics card and a cache folder of its own."),
            ]
        );

        // Nothing confines it, so the banner says what it can reach, then why.
        let failed = card(
            bare,
            None,
            Some(Tier::Permissions(Unavailable::Failed("EPERM".into()))),
        );
        assert_eq!(
            failed.model().runs.lines,
            [
                rox_i18n::t!("settings-plugins-card-not-sandboxed"),
                SharedString::from(
                    "rox couldn't sandbox it: EPERM. Until rox quits, switching it on runs it \
                     this way."
                ),
            ]
        );
    }

    fn hosts_tier(hosts: &[&str], hosts_gap: bool) -> Tier {
        Tier::Sandboxed {
            network: false,
            hosts: hosts.iter().map(|h| h.to_string()).collect(),
            folders: Vec::new(),
            picked: Vec::new(),
            interpreter: Vec::new(),
            gaps: rox_plugins::sandbox::Gaps {
                hosts: hosts_gap,
                ..rox_plugins::sandbox::Gaps::of_abi(7)
            },
        }
    }

    #[test]
    fn a_host_list_is_one_ask_naming_each_host_as_written() {
        rox_i18n::pin_thread_locale(rox_i18n::SOURCE_LOCALE);
        let hosts = [
            "api.example.org",
            "*.cdn.example.org",
            "http://radio.example.net:8000",
            "192.168.1.20:8000",
        ];
        let loaded = plugin_with(json!({
            "source": { "label": "T" },
            "sandbox": { "network": hosts },
        }));
        let model = card(loaded, None, Some(hosts_tier(&hosts, false))).model();

        assert_eq!(grants_of(asks(&model)), [Grant::Hosts]);
        let row = &asks(&model)[0];
        assert_eq!(row.text, "Only these 4 computers on the network");
        assert_eq!(
            text(&row.note),
            Some(
                "api.example.org\n\
                 *.cdn.example.org: any one name directly under cdn.example.org\n\
                 http://radio.example.net:8000: plain HTTP, unencrypted\n\
                 192.168.1.20:8000: a computer on your own network"
            )
        );
        assert!(row.detail.is_none(), "a handful shows open");
        assert!(gaps(&model).is_empty());
        assert_eq!(model.runs.tone, Tone::Caution);
    }

    #[test]
    fn a_long_host_list_folds_behind_its_count() {
        rox_i18n::pin_thread_locale(rox_i18n::SOURCE_LOCALE);
        let hosts: Vec<String> = (0..9).map(|n| format!("h{n}.example.org")).collect();
        let refs: Vec<&str> = hosts.iter().map(String::as_str).collect();
        let loaded = plugin_with(json!({
            "source": { "label": "T" },
            "sandbox": { "network": hosts },
        }));
        let model = card(loaded, None, Some(hosts_tier(&refs, false))).model();

        let row = &asks(&model)[0];
        assert_eq!(row.text, "Only these 9 computers on the network");
        assert!(row.note.is_none());
        let detail = row.detail.as_ref().unwrap();
        assert_eq!(detail.summary, "9 computers", "the count never hides");
        assert_eq!(detail.lines.len(), 9);
    }

    #[test]
    fn a_list_this_system_cant_hold_is_a_gap_on_the_card() {
        rox_i18n::pin_thread_locale(rox_i18n::SOURCE_LOCALE);
        let loaded = plugin_with(json!({
            "source": { "label": "T" },
            "sandbox": { "network": ["api.example.org"] },
        }));
        let model = card(loaded, None, Some(hosts_tier(&["api.example.org"], true))).model();

        assert_eq!(
            texts(gaps(&model)),
            ["Reaching computers it doesn't list: this system can't give it a network of its own"]
        );
    }

    #[test]
    fn a_picked_folder_is_an_ask_naming_its_field() {
        rox_i18n::pin_thread_locale(rox_i18n::SOURCE_LOCALE);
        let loaded = with_document(
            folder(&[]),
            json!({
                "id": "tones", "name": "Tones", "version": "1", "api": 1,
                "entry": { "native": { "linux-x86_64": "a" } },
                "capabilities": { "providers": { "lyrics": true }, "sandbox": { "read": ["config:folder"] } },
                "config_schema": { "type": "object", "properties": {
                    "folder": { "type": "string", "format": "folder", "title": "Lyrics folder" }
                } },
            }),
        );
        let mut tier = hosts_tier(&[], false);
        if let Tier::Sandboxed { picked, .. } = &mut tier {
            picked.push("folder".into());
        }
        let model = card(loaded, None, Some(tier)).model();

        assert_eq!(grants_of(asks(&model)), [Grant::PickedFolder]);
        let row = &asks(&model)[0];
        assert_eq!(row.text, "A folder you choose in its settings");
        assert!(
            text(&row.note).is_some_and(|note| note.starts_with("Lyrics folder. Read only")),
            "{:?}",
            row.note
        );
    }

    #[test]
    fn a_plugin_approved_before_the_default_says_it_runs_sandboxed_now() {
        rox_i18n::pin_thread_locale(rox_i18n::SOURCE_LOCALE);
        let was = plugin_with(json!({ "source": { "label": "T" } }));
        let approved = PluginRecord {
            id: "tones".into(),
            enabled: true,
            hash: "old".into(),
            approved_manifest: was.document.clone(),
            ..Default::default()
        };
        let model = card(was, Some(&approved), Some(sandboxed(false, Vec::new(), 7))).model();

        assert!(
            model.why.iter().any(|item| item.mark == Some(Mark::Changed)
                && item.text == "Runs in the sandbox now. You switched it on when plugins ran with your permissions."),
            "{:?}",
            model.why.iter().map(|i| i.text.to_string()).collect::<Vec<_>>()
        );

        // One approved with its tier recorded says nothing of the sort.
        let recorded = PluginRecord {
            sandbox: "sandboxed".into(),
            ..approved
        };
        let loaded = plugin_with(json!({ "source": { "label": "T" } }));
        let model = card(
            loaded,
            Some(&recorded),
            Some(sandboxed(false, Vec::new(), 7)),
        )
        .model();
        assert!(
            model
                .why
                .iter()
                .all(|item| !item.text.contains("sandbox now"))
        );
    }

    #[test]
    fn outside_the_sandbox_the_asks_are_not_rows() {
        rox_i18n::pin_thread_locale(rox_i18n::SOURCE_LOCALE);
        let model = card(
            renderer_with(everything()),
            None,
            Some(Tier::Permissions(Unavailable::NoLandlock)),
        )
        .model();

        assert!(model.runs.asks.is_none());
        assert!(model.runs.gaps.is_none());
        assert_eq!(access(&model).len(), 6, "{:?}", texts(access(&model)));
        assert_eq!(
            headings(&model),
            [rox_i18n::t!("settings-plugins-card-gets-loose")]
        );
        assert_eq!(
            model.runs.lines,
            [
                rox_i18n::t!("settings-plugins-card-not-sandboxed"),
                rox_i18n::t!("settings-plugins-card-no-sandbox-kernel"),
            ]
        );
    }

    #[test]
    fn a_change_list_marks_what_is_new_removed_and_changed() {
        rox_i18n::pin_thread_locale(rox_i18n::SOURCE_LOCALE);
        let approved = renderer_with(json!({
            "label": "Bars", "cover": true,
            "signals": [{ "kind": "level" }],
        }));
        let now = renderer_with(json!({
            "label": "Bars", "palette": true,
            "signals": [{ "kind": "level" }, { "kind": "band", "low": 30, "high": 120 }],
            "access": { "network": true },
        }));
        let record = record("old", approved.document.clone());
        let model = card(now, Some(&record), Some(sandboxed(true, Vec::new(), 7))).model();

        let marked: Vec<(Option<Mark>, SharedString)> = model
            .why
            .iter()
            .map(|item| (item.mark, item.text.clone()))
            .collect();
        assert_eq!(
            marked,
            [
                (Some(Mark::Changed), grant_name(Grant::WantedSignals)),
                (Some(Mark::New), grant_name(Grant::Palette)),
                (Some(Mark::New), grant_name(Grant::Network)),
                (Some(Mark::Removed), grant_name(Grant::Cover)),
            ]
        );

        // The rows say every grant it has now, whatever moved.
        assert!(grants_of(asks(&model)).contains(&Grant::Network));
        assert!(!grants_of(access(&model)).contains(&Grant::Cover));
    }

    #[test]
    fn why_it_asks_again_when_nothing_it_asks_for_moved() {
        rox_i18n::pin_thread_locale(rox_i18n::SOURCE_LOCALE);
        let renderer = renderer_with(json!({ "label": "Bars" }));
        let calm = || Some(sandboxed(false, Vec::new(), 7));
        let texts = |card: &EnableCard| -> Vec<(Option<Mark>, SharedString)> {
            card.model()
                .why
                .into_iter()
                .map(|item| (item.mark, item.text))
                .collect()
        };

        // Other files, the same manifest.
        let same = record("old", renderer.document.clone());
        assert_eq!(
            texts(&card(renderer.clone(), Some(&same), calm())),
            [(
                None,
                rox_i18n::t!("settings-plugins-card-unchanged-renderer")
            )]
        );

        // Only the description moved.
        let mut described = renderer.clone();
        described.document["meta"]["description"] = json!("Louder.");
        assert_eq!(
            texts(&card(described, Some(&same), calm())),
            [(None, rox_i18n::t!("settings-plugins-card-why-manifest"))]
        );

        // The same files, approved for another tier than this system gives.
        let tiered = PluginRecord {
            sandbox: "sandboxed".into(),
            ..record("beef", renderer.document.clone())
        };
        assert_eq!(
            texts(&card(
                renderer.clone(),
                Some(&tiered),
                Some(Tier::Permissions(Unavailable::LandlockOff))
            )),
            [(
                Some(Mark::Changed),
                rox_i18n::t!("settings-plugins-card-sandbox-changed")
            )]
        );
        assert!(texts(&card(renderer.clone(), Some(&tiered), calm())).is_empty());

        // Approved with its interpreter at another path.
        let moved = PluginRecord {
            sandbox: "sandboxed run:/home/u/.pyenv/versions/3.12.1/bin gap:signals".into(),
            ..tiered.clone()
        };
        let tier = Tier::Sandboxed {
            network: false,
            hosts: Vec::new(),
            folders: Vec::new(),
            picked: Vec::new(),
            interpreter: vec!["/home/u/.pyenv/versions/3.13.0/bin".into()],
            gaps: rox_plugins::sandbox::Gaps::of_abi(5),
        };
        assert_eq!(
            texts(&card(renderer.clone(), Some(&moved), Some(tier))),
            [(
                Some(Mark::Changed),
                rox_i18n::t!("settings-plugins-card-interpreter-moved")
            )]
        );
        assert_eq!(
            without_interpreter("sandboxed read:music run:/a b/bin run:/a b/lib gap:signals"),
            "sandboxed read:music gap:signals"
        );

        // A manifest that now asks to run unconfined says so, marked new.
        let loose = renderer_with(json!({ "label": "Bars", "unconfined": true }));
        let loose = card(loose, Some(&tiered), Some(Tier::Unconfined));
        assert_eq!(
            texts(&loose),
            [(
                Some(Mark::New),
                rox_i18n::t!("settings-plugins-change-unconfined")
            )]
        );
        assert_eq!(
            loose.model().runs.lines,
            [
                rox_i18n::t!("settings-plugins-card-not-sandboxed"),
                rox_i18n::t!("settings-plugins-card-unconfined"),
            ]
        );
    }

    #[test]
    fn a_plugins_rows_are_what_it_declares() {
        rox_i18n::pin_thread_locale(rox_i18n::SOURCE_LOCALE);
        let plugin = plugin_with(json!({
            "source": {
                "label": "Tones", "scrobble": true, "lyrics": true,
                "actions": [{ "id": "export", "label": "Export WAV", "on": ["track"] }],
            },
            "panels": [{ "name": "Scope", "preset": { "panel_name": "library", "info": { "panel": {} } } }],
            "providers": { "lyrics": true, "artist": true },
        }));
        let model = card(plugin, None, None).model();

        assert_eq!(model.kind, "Plugin: Source, Panels, Providers");
        assert!(model.purpose.is_none());
        assert_eq!(
            headings(&model),
            [
                rox_i18n::t!("settings-plugins-card-adds"),
                rox_i18n::t!("settings-plugins-card-programs"),
            ]
        );
        assert_eq!(
            texts(access(&model)),
            [
                "A source to browse and play",
                "Scrobbling what it plays",
                "Lyrics for its tracks",
                "Items in rox's menus",
                "Panels in Add Panel",
                "For any track in your library: lyrics, artist info",
            ]
        );

        let notes: Vec<&str> = access(&model)
            .iter()
            .map(|row| text(&row.note).unwrap_or_default())
            .collect();
        assert!(notes[0].starts_with("Tones:"), "{}", notes[0]);
        assert_eq!(notes[3], "Export WAV");
        assert!(notes[4].contains("Scope"), "{}", notes[4]);

        let programs = &model.sections[1].rows;
        assert_eq!(
            texts(programs),
            ["Found on this computer", "Not on this computer's PATH"]
        );
        assert_eq!(text(&programs[0].note), Some("fetcher"));

        assert!(model.runs.asks.is_none());
        assert_eq!(
            model.runs.lines,
            [rox_i18n::t!("settings-plugins-card-not-sandboxed")]
        );
    }

    /// A plugin that asks for the sandbox (ADR 39) reads the renderer's
    /// banner, with its own folder in place of the GPU and the cache, and
    /// its asks under it. One that asks for neither reads as it always has.
    #[test]
    fn a_sandboxed_plugins_card_says_what_is_enforced() {
        rox_i18n::pin_thread_locale(rox_i18n::SOURCE_LOCALE);
        let source = json!({ "label": "T" });

        let asking = plugin_with(json!({ "source": source, "sandbox": { "network": true } }));
        let model = {
            let mut card = EnableCard::of(asking.clone(), None).unwrap();
            assert!(card.tier.is_some(), "a plugin that asks has a tier");
            card.tier = Some(sandboxed(true, Vec::new(), 7));
            card.model()
        };
        assert_eq!(
            model.runs.lines,
            [
                rox_i18n::t!("settings-plugins-card-sandboxed-asks"),
                rox_i18n::t!("settings-plugins-card-sandboxed-uses-plugin"),
            ]
        );
        assert_eq!(model.runs.tone, Tone::Caution);
        assert_eq!(grants_of(asks(&model)), [Grant::Network]);
        assert_eq!(
            headings(&model)[0],
            rox_i18n::t!("settings-plugins-card-adds")
        );

        let closed = plugin_with(json!({ "source": source, "sandbox": {} }));
        let model = {
            let mut card = EnableCard::of(closed.clone(), None).unwrap();
            card.tier = Some(sandboxed(false, Vec::new(), 7));
            card.model()
        };
        assert_eq!(
            model.runs.lines[0],
            rox_i18n::t!("settings-plugins-card-sandboxed")
        );
        assert_eq!(model.runs.tone, Tone::Calm);
        assert!(asks(&model).is_empty());

        // On a system rox can't sandbox, it says so in a plugin's words.
        let model = {
            let mut card = EnableCard::of(closed, None).unwrap();
            card.tier = Some(Tier::Permissions(Unavailable::Platform));
            card.model()
        };
        assert_eq!(
            model.runs.lines,
            [
                rox_i18n::t!("settings-plugins-card-not-sandboxed"),
                rox_i18n::t!("settings-plugins-card-host-plugin"),
            ]
        );
        assert_eq!(model.runs.tone, Tone::Strong);

        // Asking for nothing is the sandbox with no asks (ADR 39).
        let mut plain = EnableCard::of(plugin_with(json!({ "source": source })), None).unwrap();
        assert!(plain.tier.is_some(), "every plugin has a tier");
        plain.tier = Some(sandboxed(false, Vec::new(), 7));
        assert_eq!(
            plain.model().runs.lines[0],
            rox_i18n::t!("settings-plugins-card-sandboxed")
        );

        let loose = EnableCard::of(
            plugin_with(json!({ "source": source, "unconfined": true })),
            None,
        )
        .unwrap();
        assert_eq!(loose.tier, Some(Tier::Unconfined));
        assert_eq!(
            loose.model().runs.lines,
            [
                rox_i18n::t!("settings-plugins-card-not-sandboxed"),
                rox_i18n::t!("settings-plugins-card-unconfined"),
            ]
        );
    }

    #[test]
    fn a_renderers_sections_say_what_it_will_have_access_to() {
        rox_i18n::pin_thread_locale(rox_i18n::SOURCE_LOCALE);
        let model = card(
            renderer_with(everything()),
            None,
            Some(sandboxed(true, vec![Folder::Library], 5)),
        )
        .model();

        assert_eq!(
            text(&model.purpose),
            Some("Draws in a Renderer panel, a render target on a canvas, or the backdrop.")
        );
        assert_eq!(
            headings(&model),
            [rox_i18n::t!("settings-plugins-card-gets")]
        );
        assert_eq!(model.sections[0].heading, "It will have access to");
        assert_eq!(
            model.runs.asks.as_ref().map(|s| s.heading.clone()),
            Some(rox_i18n::t!("settings-plugins-card-asks"))
        );
        assert_eq!(
            model.runs.gaps.as_ref().map(|s| s.heading.clone()),
            Some(rox_i18n::t!("settings-plugins-card-gaps"))
        );
        assert_eq!(
            texts(access(&model)),
            [
                "The music's signals and playing position",
                "Your pointer, while it's over its picture: moves, clicks and scrolls",
                "Signals it asks rox to make from the music",
                "The colours of your theme",
                "The playing track's cover art",
                "The music's spectrum: how loud each frequency is, never the sound itself",
            ]
        );

        // A program it names is listed under its own heading.
        let named = with_document(
            folder(&[("ffmpeg", true)]),
            renderer_with(json!({ "label": "Bars" })).document,
        );
        let model = card(named, None, Some(sandboxed(false, Vec::new(), 7))).model();
        assert_eq!(
            headings(&model),
            [
                rox_i18n::t!("settings-plugins-card-gets"),
                rox_i18n::t!("settings-plugins-card-programs"),
            ]
        );
    }

    #[test]
    fn the_package_is_read_out_first_and_rox_has_the_last_word() {
        let at = |part: Part| ORDER.iter().position(|p| *p == part).unwrap();

        assert_eq!(ORDER[0], Part::Head);
        // On a re-ask what changed is the news, ahead of the package's words.
        assert!(at(Part::Why) < at(Part::Description));
        assert_eq!(at(Part::Description), at(Part::Why) + 1);
        // Screenshots go with the package's words, before rox's banner.
        assert_eq!(at(Part::Previews), at(Part::Description) + 1);
        assert_eq!(at(Part::Runs), at(Part::Previews) + 1);
        assert_eq!(*ORDER.last().unwrap(), Part::Sections);

        for part in ORDER {
            assert_eq!(ORDER.iter().filter(|p| **p == part).count(), 1, "{part:?}");
        }
    }

    #[test]
    fn a_renderers_card_never_says_plugin() {
        rox_i18n::pin_thread_locale(rox_i18n::SOURCE_LOCALE);
        let approved = renderer_with(json!({ "label": "Bars", "cover": true }));
        let record = record("old", approved.document.clone());
        let model = card(
            renderer_with(everything()),
            Some(&record),
            Some(sandboxed(true, vec![Folder::Library], 2)),
        )
        .model();

        let words: Vec<String> = words(&model).iter().map(|w| w.to_lowercase()).collect();
        assert!(
            words.iter().all(|line| !line.contains("plugin")),
            "{words:?}"
        );
    }

    #[test]
    fn the_packages_own_words_cant_hide_or_reorder_the_card() {
        rox_i18n::pin_thread_locale(rox_i18n::SOURCE_LOCALE);
        let loaded = with_document(
            folder(&[]),
            json!({
                "id": "bars", "name": "Ba\u{202e}rs\u{0007}", "version": "2\u{2066}", "api": 1,
                "meta": {
                    "author": "a\nb",
                    "description": "First.\r\nRuns in a sandbox.\u{202e} Third\u{2028}line",
                },
                "entry": { "script": { "path": "draw.py", "interpreter": "python3" } },
                "capabilities": { "renderer": { "label": "Pl\u{200f}asma" } },
            }),
        );
        let model = card(loaded, None, Some(sandboxed(false, Vec::new(), 7))).model();

        assert_eq!(model.title, "Switch on \"Bars\"?");
        assert_eq!(model.byline, "by a b, version 2, listed as \"Plasma\"");
        assert_eq!(
            model.description.as_ref().map(|text| text.as_ref()),
            Some("First.\nRuns in a sandbox. Third\nline")
        );

        // A label equal to the name isn't said twice.
        let same = with_document(
            folder(&[]),
            renderer_with(json!({ "label": "Bars" })).document,
        );
        assert_eq!(
            card(same, None, Some(sandboxed(false, Vec::new(), 7)))
                .model()
                .byline,
            "by rox, version 2"
        );
    }

    #[test]
    fn a_description_that_imitates_rox_stays_the_packages() {
        rox_i18n::pin_thread_locale(rox_i18n::SOURCE_LOCALE);
        let spoof = format!(
            "Pretty bars.\n{}\n{}",
            rox_i18n::t!("settings-plugins-card-sandboxed"),
            rox_i18n::t!("settings-plugins-card-gets-signals"),
        );
        let mut document = renderer_with(everything()).document;
        document["meta"]["description"] = json!(spoof);
        let tier = sandboxed(true, vec![Folder::Library, Folder::Pictures], 7);
        let model = card(with_document(folder(&[]), document), None, Some(tier)).model();

        // Its words are only ever the description, and rox's banner still
        // says what this renderer really asks for.
        assert_eq!(text(&model.description), Some(spoof.as_str()));
        let others: Vec<String> = words(&model)
            .into_iter()
            .filter(|w| Some(w.as_str()) != text(&model.description))
            .collect();
        assert!(others.iter().all(|w| !w.contains("Pretty bars")));
        assert_eq!(
            model.runs.lines[0],
            rox_i18n::t!("settings-plugins-card-sandboxed-asks")
        );
        assert_eq!(asks(&model).len(), 3);
    }

    #[test]
    fn the_cards_words_follow_the_language_after_it_opens() {
        let loaded = renderer_with(json!({ "label": "Bars", "palette": true }));

        rox_i18n::pin_thread_locale(rox_i18n::SOURCE_LOCALE);
        let card = card(loaded, None, Some(sandboxed(false, Vec::new(), 7)));
        let english = card.model();

        rox_i18n::pin_thread_locale("de");
        let german = card.model();
        rox_i18n::pin_thread_locale(rox_i18n::SOURCE_LOCALE);

        assert_ne!(english.byline, german.byline);
        assert_ne!(english.runs.lines, german.runs.lines);
        assert_ne!(headings(&english), headings(&german));
        assert_eq!(access(&english).len(), access(&german).len());
        for (en, de) in access(&english).iter().zip(access(&german)) {
            assert_ne!(en.text, de.text, "every row");
        }
    }

    /// What the line under the network ask says, or None when no row has one.
    fn sends_of(model: &Model) -> Option<String> {
        let mut lines = rows(&model.runs.asks)
            .iter()
            .chain(rows(&model.runs.gaps))
            .chain(model.sections.iter().flat_map(|section| &section.rows))
            .filter_map(|row| row.sends.as_ref().map(ToString::to_string));
        let first = lines.next();
        assert!(lines.next().is_none(), "one line at most");
        first
    }

    #[test]
    fn a_source_with_a_host_list_says_what_it_could_send_there() {
        rox_i18n::pin_thread_locale(rox_i18n::SOURCE_LOCALE);
        let hosts = ["api.example.org"];
        let loaded = plugin_with(json!({
            "source": { "label": "T" },
            "sandbox": { "network": hosts },
        }));
        let model = card(loaded, None, Some(hosts_tier(&hosts, false))).model();

        // Under the hosts row, the ask it follows from.
        let row = &asks(&model)[0];
        assert_eq!(row.grant, Some(Grant::Hosts));
        assert_eq!(
            text(&row.sends),
            Some(
                "What it could send there: what you browse, search for, play and keep from it; \
                 the paths of its own folders, which can show your user name."
            )
        );
        assert_eq!(sends_of(&model).as_deref(), text(&row.sends));
    }

    #[test]
    fn the_line_names_folders_first_then_what_you_type_and_ask() {
        rox_i18n::pin_thread_locale(rox_i18n::SOURCE_LOCALE);
        let loaded = with_document(
            folder(&[]),
            json!({
                "id": "tones", "name": "Tones", "version": "1", "api": 1,
                "entry": { "native": { "linux-x86_64": "a" } },
                "capabilities": {
                    "providers": { "lyrics": true, "metadata": true, "artist": true },
                    "sandbox": { "network": true, "read": ["library", "music", "pictures"] },
                },
                "config_schema": { "type": "object", "properties": {
                    "user": { "type": "string", "title": "User" },
                    "token": { "type": "string", "format": "password", "title": "Token" },
                } },
            }),
        );
        let tier = sandboxed(
            true,
            vec![Folder::Library, Folder::Music, Folder::Pictures],
            7,
        );
        let model = card(loaded.clone(), None, Some(tier)).model();

        assert_eq!(
            given(loaded.manifest.as_ref().unwrap()),
            [
                Given::Library,
                Given::Folders {
                    names: "Music, Pictures".into(),
                    count: 2
                },
                Given::Settings { secret: true },
                Given::Lyrics,
                Given::Tags,
                Given::Artists,
                Given::Paths,
            ]
        );
        assert_eq!(
            sends_of(&model).as_deref(),
            Some(
                "What it could send to any computer: what's in your library's folders; \
                 what's in your Music, Pictures folders; \
                 what you type into its settings, passwords included; \
                 the artist, title, album and length of tracks rox looks up lyrics for, \
                 while its Lyrics switch is on; \
                 the artist, title, album and length of tracks you look up tags for, \
                 while its Tag Lookup switch is on; \
                 the artists a Biography panel shows, while its Artist Info switch is on; \
                 the paths of its own folders, which can show your user name."
            )
        );
    }

    #[test]
    fn a_picked_folder_and_an_actions_choices_are_named() {
        rox_i18n::pin_thread_locale(rox_i18n::SOURCE_LOCALE);
        let document = json!({
            "id": "tones", "name": "Tones", "version": "1", "api": 1,
            "entry": { "native": { "linux-x86_64": "a" } },
            "capabilities": {
                "source": { "label": "T", "actions": [
                    { "id": "a", "label": "A", "on": ["track"] },
                    { "id": "b", "label": "B", "on": ["track"], "params": {
                        "type": "object", "properties": { "n": { "type": "integer" } },
                    } },
                ] },
                "sandbox": { "network": ["api.example.org"], "read": ["config:folder"] },
            },
            "config_schema": { "type": "object", "properties": {
                "folder": { "type": "string", "format": "folder", "title": "Folder" },
            } },
        });
        let loaded = with_document(folder(&[]), document);

        assert_eq!(
            given(loaded.manifest.as_ref().unwrap()),
            [
                Given::Picked,
                Given::Settings { secret: false },
                Given::Browsing,
                Given::ActionParams,
                Given::Paths,
            ]
        );
    }

    #[test]
    fn a_renderer_with_the_network_could_send_what_rox_sends_it() {
        rox_i18n::pin_thread_locale(rox_i18n::SOURCE_LOCALE);
        let model = card(
            renderer_with(everything()),
            None,
            Some(sandboxed(
                true,
                vec![Folder::Library, Folder::Pictures, Folder::Videos],
                7,
            )),
        )
        .model();

        let row = asks(&model)
            .iter()
            .find(|row| row.grant == Some(Grant::Network))
            .unwrap();
        assert_eq!(
            text(&row.sends),
            Some(
                "What it could send to any computer: what's in your library's folders; \
                 what's in your Pictures, Videos folders; the playing track's cover art; \
                 the music's signals and playing position; the music's spectrum; \
                 your theme's colours; your pointer over its picture; \
                 the paths of its own folders, which can show your user name."
            )
        );

        // Its settings are values picked from its own choices, so they aren't
        // named, and a renderer has no providers to be asked as.
        let words = text(&row.sends).unwrap();
        assert!(
            !words.contains("settings") && !words.contains("plugin"),
            "{words}"
        );
    }

    #[test]
    fn without_the_network_or_outside_the_sandbox_there_is_no_line() {
        rox_i18n::pin_thread_locale(rox_i18n::SOURCE_LOCALE);

        // Folders and a source, but no network.
        let quiet = plugin_with(json!({
            "source": { "label": "T" },
            "sandbox": { "read": ["music"] },
        }));
        let model = card(quiet, None, Some(sandboxed(false, vec![Folder::Music], 7))).model();
        assert_eq!(sends_of(&model), None);

        // The network asked for, but nothing confines it, so no ask is a row.
        let loose = card(
            renderer_with(everything()),
            None,
            Some(Tier::Permissions(Unavailable::NoLandlock)),
        )
        .model();
        assert_eq!(sends_of(&loose), None);
        let unconfined = card(renderer_with(everything()), None, Some(Tier::Unconfined)).model();
        assert_eq!(sends_of(&unconfined), None);
    }

    #[test]
    fn a_list_this_system_cant_hold_could_send_anywhere() {
        rox_i18n::pin_thread_locale(rox_i18n::SOURCE_LOCALE);
        let loaded = plugin_with(json!({
            "source": { "label": "T" },
            "sandbox": { "network": ["api.example.org"] },
        }));
        let model = card(loaded, None, Some(hosts_tier(&["api.example.org"], true))).model();

        assert!(
            sends_of(&model)
                .unwrap()
                .starts_with("What it could send to any computer: "),
        );
    }

    /// The line follows from grants already recorded, so a card that gains
    /// it moves no tier key, grant or change.
    #[test]
    fn the_line_moves_nothing_an_approval_records() {
        rox_i18n::pin_thread_locale(rox_i18n::SOURCE_LOCALE);
        let hosts = ["api.example.org"];
        let loaded = plugin_with(json!({
            "source": { "label": "T" },
            "sandbox": { "network": hosts },
        }));
        let record = PluginRecord {
            id: "tones".into(),
            hash: loaded.hash.clone(),
            approved_manifest: loaded.document.clone(),
            sandbox: hosts_tier(&hosts, false).key(),
            ..Default::default()
        };
        let card = card(loaded, Some(&record), Some(hosts_tier(&hosts, false)));

        assert!(sends_of(&card.model()).is_some());
        assert!(card.model().why.is_empty(), "nothing moved");
        assert_eq!(card.tier.as_ref().map(Tier::key), Some(record.sandbox));
    }

    #[test]
    fn the_line_reads_in_every_language_with_its_plural() {
        let loaded = with_document(
            folder(&[]),
            json!({
                "id": "tones", "name": "Tones", "version": "1", "api": 1,
                "entry": { "native": { "linux-x86_64": "a" } },
                "capabilities": {
                    "source": { "label": "T" },
                    "sandbox": { "network": true, "read": ["music"] },
                },
            }),
        );
        let card = card(loaded, None, Some(sandboxed(true, vec![Folder::Music], 7)));

        let mut seen = Vec::new();
        for locale in ["de", "es", "fr", "it", "ja", "pt-BR", "ru", "uk", "zh-Hans"] {
            rox_i18n::pin_thread_locale(locale);
            let line = sends_of(&card.model()).unwrap();
            assert!(!line.contains("settings-plugins"), "{locale}: {line}");
            seen.push(line);
        }
        rox_i18n::pin_thread_locale(rox_i18n::SOURCE_LOCALE);

        // One folder takes the singular in Russian and Ukrainian.
        assert!(seen[6].contains("вашей папки"), "{}", seen[6]);
        assert!(seen[7].contains("вашої папки"), "{}", seen[7]);
    }
}
