//! The enable card (ADR 30, ADR 37): what a package is and what it's given,
//! read out before it runs for the first time or again after it changed.
//! Switching a package on is the approving act, and this card is the one
//! dialog in front of it. The Plugins and Renderers settings pages raise it
//! over the settings window, and a canvas or a Renderer panel raises the same
//! card over its own window when a renderer that isn't ready is picked there.
//!
//! Only [`EnableCard::accept`] approves, and only a Switch On press on a card
//! calls it. Building a card approves nothing.
//!
//! The words come from a [`Model`] the view draws: the package, why the card
//! is up again, how it runs with each ask past the sandbox, and what rox
//! sends it or what it adds. A renderer's tier (ADR 38) sets the banner's
//! tone, and the approval records exactly that tier. Only detail is ever
//! folded away. Every grant and every ask is a row of its own, shown open.

use std::cell::Cell;
use std::rc::Rc;

use gpui::{App, Div, EntityId, FontWeight, Rgba, SharedString, Window, div, prelude::*, px, svg};
use rox_core::settings::{PluginRecord, Settings};
use rox_design::assets::icons;
use rox_design::{palette, tokens};
use rox_panel_kit::ui as settings_ui;
use rox_plugins::Loaded;
use rox_plugins::manifest::{Manifest, ProviderDomain, misleads};
use rox_plugins::sandbox::{Folder, Tier, Unavailable};
use rox_services::plugins::{self as host, Change, Grant, Since};

/// How long a line from the package can run on the card. A manifest can be
/// 256 KiB, and none of it may push rox's own words off the card.
const NAME_MAX: usize = 64;
const VERSION_MAX: usize = 32;
const DESCRIPTION_MAX: usize = 1000;

/// Past this many characters, or this many lines, the description folds to
/// [`DESCRIPTION_LINES`] behind More.
const DESCRIPTION_FOLD: usize = 160;
const DESCRIPTION_LINES: usize = 3;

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
    /// What a renderer runs as here, read when the card opened: what
    /// Switch On approves. None for a plugin.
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
    fn icon(self) -> &'static str {
        match self {
            Tone::Calm => icons::LOCK,
            Tone::Caution => icons::LOCK_OPEN,
            Tone::Strong => icons::SHIELD_OFF,
        }
    }

    fn color(self) -> Rgba {
        match self {
            Tone::Calm => palette::tone_good(),
            Tone::Caution | Tone::Strong => palette::tone_warn(),
        }
    }
}

/// Whether a change list's item is asked for, given up, or moved.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Mark {
    New,
    Removed,
    Changed,
}

/// The card's words, built without a window.
pub(crate) struct Model {
    pub(crate) title: SharedString,
    /// Renderer, or Plugin with what it declares.
    pub(crate) kind: SharedString,
    pub(crate) byline: SharedString,
    /// The package's own words, cleaned and capped.
    pub(crate) description: Option<SharedString>,
    /// Why the card is up again. None on a first approval.
    pub(crate) why: Vec<Item>,
    pub(crate) runs: Runs,
    /// What rox sends a renderer, or what a plugin adds to rox.
    pub(crate) receives: Vec<Row>,
}

pub(crate) struct Item {
    pub(crate) mark: Option<Mark>,
    pub(crate) text: SharedString,
}

/// How it runs: the banner, and each ask past the sandbox under it.
pub(crate) struct Runs {
    pub(crate) tone: Tone,
    /// The first is the banner's sentence. Any after it add to it.
    pub(crate) lines: Vec<SharedString>,
    pub(crate) asks: Vec<Row>,
}

pub(crate) struct Row {
    pub(crate) icon: &'static str,
    pub(crate) label: SharedString,
    pub(crate) clause: SharedString,
    /// Detail, folded until it's opened. The row's label and clause always
    /// show.
    pub(crate) detail: Option<Detail>,
}

pub(crate) struct Detail {
    /// What the fold says while it's shut, like "5 signals".
    pub(crate) summary: SharedString,
    pub(crate) lines: Vec<SharedString>,
}

impl Row {
    fn new(icon: &'static str, label: SharedString, clause: SharedString) -> Row {
        Row {
            icon,
            label,
            clause,
            detail: None,
        }
    }
}

impl EnableCard {
    pub(crate) fn of(folder: Loaded, record: Option<&PluginRecord>) -> Option<EnableCard> {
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
            Some(approved) if manifest.is_renderer() => (
                host::dropped(approved, &folder.document),
                host::grants_in(approved),
            ),
            _ => (Vec::new(), Vec::new()),
        };

        let tier = manifest
            .capabilities
            .renderer
            .as_ref()
            .map(|cap| rox_services::renderers::tier(&folder, cap));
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
            Some(Tier::Sandboxed {
                network,
                folders,
                interpreter,
                gaps,
            }) => match *network || !folders.is_empty() || !interpreter.is_empty() || gaps.any() {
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
        Model {
            title: self.title(),
            kind: self.kind(),
            byline: self.byline(),
            description: self.description(),
            why: self.why(),
            runs: self.runs(),
            receives: match self.manifest.is_renderer() {
                true => self.renderer_rows(),
                false => self.plugin_rows(),
            },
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
                    text: grant_label(*grant),
                }),
        );

        // The same files, approved for another tier than this system gives
        // them now, or for an interpreter at another path. A declared change
        // already says why the tier moved.
        let moved = match (&self.approved_tier, &self.tier) {
            (Some(was), Some(now)) if !declared && *was != now.key() => Some(
                match without_interpreter(was) == without_interpreter(&now.key()) {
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
                grant_label(*grant),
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
        let reach = || rox_i18n::t!("settings-plugins-card-reach");

        let Some(tier) = &self.tier else {
            return Runs {
                tone: Tone::Strong,
                lines: vec![rox_i18n::t!("settings-plugins-card-runs"), reach()],
                asks: Vec::new(),
            };
        };

        let lines = match tier {
            Tier::Sandboxed {
                network,
                folders,
                interpreter,
                ..
            } => vec![
                match *network || !folders.is_empty() || !interpreter.is_empty() {
                    true => rox_i18n::t!("settings-plugins-card-sandboxed-asks"),
                    false => rox_i18n::t!("settings-plugins-card-sandboxed"),
                },
            ],

            Tier::Unconfined => vec![rox_i18n::t!("settings-plugins-card-unconfined")],

            Tier::Permissions(why) => vec![
                match why {
                    Unavailable::Platform => rox_i18n::t!("settings-plugins-card-host"),
                    Unavailable::NoLandlock => {
                        rox_i18n::t!("settings-plugins-card-no-sandbox-kernel")
                    }
                    Unavailable::LandlockOff => {
                        rox_i18n::t!("settings-plugins-card-no-sandbox-off")
                    }
                    Unavailable::NoSeccomp => {
                        rox_i18n::t!("settings-plugins-card-no-sandbox-seccomp")
                    }
                    Unavailable::Failed(error) => rox_i18n::t!(
                        "settings-plugins-card-no-sandbox-failed",
                        error = error.as_str()
                    ),
                },
                reach(),
            ],
        };

        let mut asks: Vec<Row> = host::grants(&self.manifest)
            .into_iter()
            .filter(|grant| is_ask(*grant) && self.says(*grant))
            .map(|grant| self.grant_row(grant))
            .collect();

        if let Tier::Sandboxed {
            interpreter, gaps, ..
        } = tier
        {
            // The paths themselves, since only they say whose program it is.
            if !interpreter.is_empty() {
                let paths: Vec<String> = interpreter
                    .iter()
                    .map(|path| path.display().to_string())
                    .collect();
                asks.push(Row::new(
                    icons::SQUARE_TERMINAL,
                    rox_i18n::t!("settings-plugins-card-row-interpreter"),
                    rox_i18n::t!(
                        "settings-plugins-card-row-interpreter-clause",
                        paths = paths.join(", ")
                    ),
                ));
            }

            let gap = |key: &str| {
                Row::new(
                    icons::ALERT,
                    rox_i18n::t!("settings-plugins-card-row-gap"),
                    rox_i18n::t!(key),
                )
            };
            if gaps.signals {
                asks.push(gap("settings-plugins-card-gap-signals"));
            }
            if gaps.truncate {
                asks.push(gap("settings-plugins-card-gap-truncate"));
            }
        }

        Runs {
            tone: self.tone(),
            lines,
            asks,
        }
    }

    /// What rox sends a renderer, from the grants the host hands it, so the
    /// card can't promise less than it gets.
    fn renderer_rows(&self) -> Vec<Row> {
        let manifest = &self.manifest;
        let label = manifest
            .capabilities
            .renderer
            .as_ref()
            .map(|cap| plain(&cap.label, NAME_MAX, false))
            .unwrap_or_default();

        let mut rows = vec![Row::new(
            icons::MONITOR_PLAY,
            rox_i18n::t!("settings-plugins-card-row-draws"),
            rox_i18n::t!("settings-plugins-card-row-draws-clause", label = label),
        )];
        rows.extend(
            host::grants(manifest)
                .into_iter()
                .filter(|grant| !is_ask(*grant))
                .map(|grant| self.grant_row(grant)),
        );
        rows.extend(self.program_rows());

        rows
    }

    /// A grant as its row. A new grant needs an arm here, and the compiler
    /// asks for one in [`grant_label`] too.
    fn grant_row(&self, grant: Grant) -> Row {
        let (icon, clause) = match grant {
            Grant::MusicSignals => (
                icons::ACTIVITY,
                rox_i18n::t!("settings-plugins-card-row-signals-clause"),
            ),
            Grant::Pointer => (
                icons::POINTER,
                rox_i18n::t!("settings-plugins-card-row-pointer-clause"),
            ),
            Grant::WantedSignals => (
                icons::AUDIO_WAVEFORM,
                rox_i18n::t!("settings-plugins-card-row-wanted-clause"),
            ),
            Grant::Palette => (
                icons::PALETTE,
                rox_i18n::t!("settings-plugins-card-row-palette-clause"),
            ),
            Grant::Cover => (
                icons::IMAGE,
                rox_i18n::t!("settings-plugins-card-row-cover-clause"),
            ),
            Grant::Spectrum => (
                icons::AUDIO_LINES,
                rox_i18n::t!("settings-plugins-card-row-spectrum-clause"),
            ),
            Grant::Network => (
                icons::GLOBE,
                rox_i18n::t!("settings-plugins-card-row-network-clause"),
            ),
            Grant::ReadLibrary => (
                icons::MUSIC,
                rox_i18n::t!("settings-plugins-card-row-library-clause"),
            ),
            // The folders themselves, in the clause: they're the ask.
            Grant::ReadFolders => (
                icons::FOLDER,
                rox_i18n::t!(
                    "settings-plugins-card-row-folders-clause",
                    folders = folder_list(&self.manifest)
                ),
            ),
        };

        let detail = (grant == Grant::WantedSignals).then(|| {
            let signals = wanted_signals(&self.manifest);
            Detail {
                summary: rox_i18n::t!(
                    "settings-plugins-card-row-wanted-count",
                    count = signals.len()
                ),
                lines: signals.into_iter().map(Into::into).collect(),
            }
        });

        Row {
            icon,
            label: grant_label(grant),
            clause,
            detail,
        }
    }

    /// What a plugin adds to rox, from what its manifest declares.
    fn plugin_rows(&self) -> Vec<Row> {
        let caps = &self.manifest.capabilities;
        let mut rows = Vec::new();

        if let Some(source) = &caps.source {
            rows.push(Row::new(
                icons::DATABASE,
                rox_i18n::t!("settings-plugins-card-role-source"),
                rox_i18n::t!(
                    "settings-plugins-card-source",
                    label = plain(&source.label, NAME_MAX, false)
                ),
            ));
            if source.scrobble {
                rows.push(Row::new(
                    icons::CLOUD_UPLOAD,
                    rox_i18n::t!("settings-plugins-card-row-scrobbles"),
                    rox_i18n::t!("settings-plugins-card-scrobbles"),
                ));
            }
            if source.lyrics {
                rows.push(Row::new(
                    icons::FILE_TEXT,
                    rox_i18n::t!("settings-plugins-card-row-lyrics"),
                    rox_i18n::t!("settings-plugins-card-lyrics"),
                ));
            }
            if source.favourites.is_some() {
                rows.push(Row::new(
                    icons::HEART,
                    rox_i18n::t!("settings-plugins-card-row-favourites"),
                    rox_i18n::t!("settings-plugins-card-favourites"),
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
                    rox_i18n::t!("settings-plugins-card-row-actions"),
                    rox_i18n::t!("settings-plugins-card-actions", actions = labels.join(", ")),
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
                rox_i18n::t!("settings-plugins-card-role-panels"),
                rox_i18n::t!("settings-plugins-card-panels", panels = names.join(", ")),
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
                rox_i18n::t!("settings-plugins-card-role-providers"),
                rox_i18n::t!(
                    "settings-plugins-card-providers",
                    domains = domains.join(", ")
                ),
            ));
        }

        rows.extend(self.program_rows());
        rows
    }

    /// The programs its manifest names, as found on this computer or not.
    /// The list informs and grants nothing.
    fn program_rows(&self) -> Vec<Row> {
        self.folder
            .programs
            .iter()
            .map(|(program, found)| {
                let program = plain(program, NAME_MAX, false);
                Row::new(
                    icons::SQUARE_TERMINAL,
                    rox_i18n::t!("settings-plugins-card-row-program"),
                    match found {
                        true => {
                            rox_i18n::t!("settings-plugins-card-program-found", program = program)
                        }
                        false => {
                            rox_i18n::t!("settings-plugins-card-program-missing", program = program)
                        }
                    },
                )
            })
            .collect()
    }

    /// The card's words, in the order every host reads them out: the
    /// package, why it's asked again, how it runs, then what it's given.
    /// The head and the banner stay put and the rest scrolls, so a long
    /// card never pushes the buttons or the banner out of view.
    pub(crate) fn body(&self) -> Div {
        div().flex().flex_col().min_h_0().child(CardView {
            model: self.model(),
            open: self.open.clone(),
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

/// The asks a sandboxed renderer makes past its package, its cache and the
/// GPU. They go under the banner; every other grant is something rox sends.
fn is_ask(grant: Grant) -> bool {
    matches!(
        grant,
        Grant::Network | Grant::ReadLibrary | Grant::ReadFolders
    )
}

fn on_off(on: bool) -> Mark {
    match on {
        true => Mark::New,
        false => Mark::Removed,
    }
}

/// Text from the package as the card shows it: no control or direction
/// characters, which could hide or reorder rox's own words around it, and
/// at most `max` characters. `lines` keeps its line breaks; otherwise every
/// break is a space.
fn plain(text: &str, max: usize, lines: bool) -> String {
    let mut out = String::new();

    for (count, c) in text.trim().chars().filter(|c| *c != '\r').enumerate() {
        if count == max {
            out.truncate(out.trim_end().len());
            out.push_str("...");
            break;
        }

        let c = match c {
            '\n' | '\u{2028}' | '\u{2029}' if lines => '\n',
            '\n' | '\t' | '\u{2028}' | '\u{2029}' => ' ',
            c if misleads(c) => continue,
            c => c,
        };
        out.push(c);
    }

    out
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

/// A grant's two or three words, as its row and the change list name it.
fn grant_label(grant: Grant) -> SharedString {
    rox_i18n::t!(match grant {
        Grant::MusicSignals => "settings-plugins-card-row-signals",
        Grant::Pointer => "settings-plugins-card-row-pointer",
        Grant::WantedSignals => "settings-plugins-card-row-wanted",
        Grant::Palette => "settings-plugins-card-row-palette",
        Grant::Cover => "settings-plugins-card-row-cover",
        Grant::Spectrum => "settings-plugins-card-row-spectrum",
        Grant::Network => "settings-plugins-card-row-network",
        Grant::ReadLibrary => "settings-plugins-card-row-library",
        Grant::ReadFolders => "settings-plugins-card-row-folders",
    })
}

/// The user's folders a renderer asks to read, past the library, named as
/// the card names them.
fn folder_list(manifest: &Manifest) -> String {
    let folders = manifest
        .capabilities
        .renderer
        .as_ref()
        .map(|cap| cap.access.folders())
        .unwrap_or_default();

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
}

impl RenderOnce for CardView {
    fn render(self, window: &mut Window, _cx: &mut App) -> impl IntoElement {
        let host = window.current_view();
        let Model {
            title,
            kind,
            byline,
            description,
            why,
            runs,
            receives,
        } = self.model;
        let open = self.open;

        let head = div()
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
            );

        let list = div()
            .id("enable-card-list")
            .min_h_0()
            .overflow_y_scroll()
            .flex()
            .flex_col()
            .gap(tokens::SPACE_MD)
            .children(description.map(|text| description_view(text, &open, host)))
            .child(
                div().flex().flex_col().gap(tokens::SPACE_SM).children(
                    receives
                        .into_iter()
                        .map(|row| row_view(row, palette::text_muted(), &open, host)),
                ),
            );

        div()
            .flex()
            .flex_col()
            .min_h_0()
            .gap(tokens::SPACE_MD)
            .child(head)
            .when(!why.is_empty(), |d| d.child(why_view(why)))
            .child(runs_view(runs, &open, host))
            .child(list)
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

/// Why the card is up again, first, with what moved marked.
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

/// The banner: how it runs, in a tone that says how much it can reach, with
/// each ask as its own row under it.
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
            runs.asks
                .into_iter()
                .map(|row| row_view(row, color, open, host)),
        )
}

/// A row: its icon, its few words, and the clause that says exactly what
/// it means. Detail folds under it; the row itself never does.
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
                        .child(row.label),
                )
                .child(
                    div()
                        .text_xs()
                        .text_color(palette::text_muted())
                        .child(row.clause),
                )
                .children(detail),
        )
}

/// The package's own words, set apart under its own label so they never
/// read as something rox says.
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

    div()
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
                .w_full()
                .text_xs()
                .italic()
                .text_color(palette::text_muted())
                .when(folds && !shown, |d| {
                    d.line_clamp(DESCRIPTION_LINES).text_ellipsis()
                })
                .child(text),
        )
        .children(toggle)
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::{Value, json};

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
        loaded.manifest = Some(rox_plugins::manifest::parse(&document.to_string()).unwrap());
        loaded.document = document;
        loaded
    }

    fn plugin_with(capabilities: Value) -> Loaded {
        with_document(
            folder(&[("yt-dlp", true), ("ffmpeg", false)]),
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
            folders,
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

    fn labels(rows: &[Row]) -> Vec<SharedString> {
        rows.iter().map(|row| row.label.clone()).collect()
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
        for grant in grants {
            let rows = match is_ask(grant) {
                true => &model.runs.asks,
                false => &model.receives,
            };
            assert!(
                labels(rows).contains(&grant_label(grant)),
                "{grant:?} has no row: {:?}",
                labels(rows)
            );
        }

        // What it draws, then the six it's sent.
        assert_eq!(model.receives.len(), 7);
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

        // Network, the library, the folders, the interpreter, two gaps.
        assert_eq!(model.runs.asks.len(), 6, "{:?}", labels(&model.runs.asks));
        assert!(model.runs.asks.iter().all(|row| row.detail.is_none()));

        let clauses: Vec<&str> = model
            .runs
            .asks
            .iter()
            .map(|row| row.clause.as_ref())
            .collect();
        assert!(
            clauses.iter().any(|c| c.contains("Pictures, Videos")),
            "{clauses:?}"
        );
        assert!(
            clauses
                .iter()
                .any(|c| c.contains("/home/u/.pyenv/versions/3.12.1/bin")),
            "{clauses:?}"
        );

        // Only the list of signals folds, under a row that says it's asked.
        let folded: Vec<&Row> = model
            .receives
            .iter()
            .filter(|row| row.detail.is_some())
            .collect();
        assert_eq!(folded.len(), 1);
        assert_eq!(folded[0].label, grant_label(Grant::WantedSignals));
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

        let calm = card(bare.clone(), None, Some(sandboxed(false, Vec::new(), 7)));
        assert!(!calm.cautious());
        assert_eq!(
            calm.model().runs.lines,
            [SharedString::from(
                "Runs in a sandbox. It can use the graphics card and its own cache, \
                 and can't read your files or reach the network."
            )]
        );

        // Nothing confines it, so the banner says what it can reach.
        let failed = card(
            bare,
            None,
            Some(Tier::Permissions(Unavailable::Failed("EPERM".into()))),
        );
        assert_eq!(
            failed.model().runs.lines,
            [
                SharedString::from(
                    "rox couldn't sandbox it: EPERM. If you switch it on, it runs as a \
                     program with your permissions until rox quits."
                ),
                rox_i18n::t!("settings-plugins-card-reach"),
            ]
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

        assert!(model.runs.asks.is_empty());
        assert_eq!(model.receives.len(), 7, "{:?}", labels(&model.receives));
        assert_eq!(
            model.runs.lines[0],
            rox_i18n::t!("settings-plugins-card-no-sandbox-kernel")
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
                (Some(Mark::Changed), grant_label(Grant::WantedSignals)),
                (Some(Mark::New), grant_label(Grant::Palette)),
                (Some(Mark::New), grant_label(Grant::Network)),
                (Some(Mark::Removed), grant_label(Grant::Cover)),
            ]
        );

        // The rows say every grant it has now, whatever moved.
        assert!(labels(&model.runs.asks).contains(&grant_label(Grant::Network)));
        assert!(!labels(&model.receives).contains(&grant_label(Grant::Cover)));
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
            folders: Vec::new(),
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
            [rox_i18n::t!("settings-plugins-card-unconfined")]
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
        assert_eq!(
            labels(&model.receives),
            [
                "Source",
                "Scrobbling",
                "Lyrics",
                "Menu actions",
                "Panels",
                "Providers",
                "Program",
                "Program",
            ]
            .map(SharedString::from)
        );
        let clauses: Vec<&str> = model
            .receives
            .iter()
            .map(|row| row.clause.as_ref())
            .collect();
        assert!(clauses[3].contains("Export WAV"), "{}", clauses[3]);
        assert!(clauses[4].contains("Scope"), "{}", clauses[4]);
        assert!(clauses[5].contains("lyrics, artist info"), "{}", clauses[5]);
        assert!(
            clauses[7].contains("isn't on this computer's PATH"),
            "{}",
            clauses[7]
        );
        assert!(model.runs.asks.is_empty());
        assert_eq!(
            model.runs.lines,
            [
                rox_i18n::t!("settings-plugins-card-runs"),
                rox_i18n::t!("settings-plugins-card-reach"),
            ]
        );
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

        let words: Vec<String> = [model.title, model.kind, model.byline]
            .into_iter()
            .chain(model.runs.lines)
            .chain(model.why.into_iter().map(|item| item.text))
            .chain(
                model
                    .runs
                    .asks
                    .into_iter()
                    .chain(model.receives)
                    .flat_map(|row| [row.label, row.clause]),
            )
            .map(|line| line.to_lowercase())
            .collect();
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
                "capabilities": { "renderer": { "label": "B\u{200f}ars" } },
            }),
        );
        let model = card(loaded, None, Some(sandboxed(false, Vec::new(), 7))).model();

        assert_eq!(model.title, "Switch on \"Bars\"?");
        assert_eq!(model.byline, "by a b, version 2");
        assert_eq!(
            model.description.as_ref().map(|text| text.as_ref()),
            Some("First.\nRuns in a sandbox. Third\nline")
        );
        assert!(model.receives[0].clause.starts_with("Bars,"));

        assert_eq!(
            plain(&"x".repeat(80), NAME_MAX, false).chars().count(),
            NAME_MAX + 3
        );
        assert_eq!(plain("  short  ", NAME_MAX, false), "short");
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
        assert_eq!(english.receives.len(), german.receives.len());
        for (en, de) in english.receives.iter().zip(&german.receives) {
            assert_ne!(en.clause, de.clause, "every row");
        }
    }
}
