use gpui::{
    AnyElement, AnyView, App, Div, FontWeight, MouseButton, Pixels, Rgba, SharedString, Stateful,
    Svg, Window, div, prelude::*, px, relative, svg,
};
use gpui_component::tooltip::Tooltip;
use gpui_component::{Icon, Sizable as _};
use rox_design::assets::icons;
use rox_design::{palette, tokens};
use rox_net::sources::addons::{self as wire, Kind, Link, Tier};

use super::{Entry, HOSTS_SHOWN, Listing, builds_here};
use crate::enable_card::{Reach, Tone, no_sandbox, sandboxed_line};

const RUNS_TIP_W: Pixels = px(280.);

// ── How an entry runs ──

fn tier_tone(tier: &Tier, sandbox_here: bool) -> Tone {
    match tier {
        Tier::Sandboxed | Tier::Asks(_) if !sandbox_here => Tone::Strong,
        Tier::Sandboxed => Tone::Calm,
        Tier::Asks(_) => Tone::Caution,
        Tier::Unconfined | Tier::Unknown => Tone::Strong,
    }
}

pub(super) fn tier_words(tier: &Tier, sandbox_here: bool) -> (&'static str, SharedString, Rgba) {
    let said = match tier {
        Tier::Sandboxed | Tier::Asks(_) if !sandbox_here => rox_i18n::t!("addons-tier-here"),
        Tier::Sandboxed => rox_i18n::t!("addons-tier-sandboxed"),
        Tier::Asks(asks) => match (asks.network, asks.read.is_empty()) {
            (true, false) => rox_i18n::t!("addons-tier-network-folders"),
            (true, true) => rox_i18n::t!("addons-tier-network"),
            (false, _) => rox_i18n::t!("addons-tier-folders"),
        },
        Tier::Unconfined => rox_i18n::t!("addons-tier-unconfined"),
        Tier::Unknown => rox_i18n::t!("addons-tier-unknown"),
    };
    let tone = tier_tone(tier, sandbox_here);

    (tone.icon(), said, tone.color())
}

pub(super) fn mark(icon: &'static str, said: SharedString, color: Rgba) -> Div {
    div()
        .flex()
        .items_center()
        .gap(px(3.))
        .min_w_0()
        .text_xs()
        .text_color(color)
        .child(svg().path(icon).size(px(12.)).flex_none().text_color(color))
        .child(div().truncate().child(said))
}

/// A row's marks are icons alone, and each says itself on hover.
pub(super) fn icon_mark(
    id: (&'static str, usize),
    icon: &'static str,
    color: Rgba,
    tip: impl Fn(&mut Window, &mut App) -> AnyView + 'static,
) -> Stateful<Div> {
    div()
        .id(id)
        .flex_none()
        .p(px(2.))
        .child(svg().path(icon).size(px(13.)).text_color(color))
        .tooltip(tip)
}

fn tier_mark(ix: usize, entry: &Entry, tier: &Tier, listing: &Listing) -> Stateful<Div> {
    let (icon, _, color) = tier_words(tier, listing.unavailable.is_none());
    let lines = runs_lines(entry, tier, listing);
    let asks = tier.asks().filter(|_| listing.unavailable.is_none());
    let asks = asks.map(ask_rows).unwrap_or_default();

    icon_mark(("addons-tier", ix), icon, color, move |window, cx| {
        let (lines, asks) = (lines.clone(), asks.clone());

        // A set width and a block per line, or wrapped text measures one line tall.
        Tooltip::element(move |_, _| {
            div()
                .w(RUNS_TIP_W)
                .children(lines.iter().cloned().map(|line| div().child(line)))
                .children(asks.iter().cloned().map(|(icon, text, note)| {
                    div()
                        .pt(tokens::SPACE_XS)
                        .child(ask_row(icon, text, note, color))
                }))
        })
        .build(window, cx)
    })
}

pub(super) fn row_marks(ix: usize, entry: &Entry, listing: &Listing) -> Option<Div> {
    let tier = entry.tier.as_ref()?;
    let platforms = entry.platforms.as_deref().unwrap_or_default();

    let mut marks = div().flex_none().flex().items_center().gap(px(4.));

    if matches!(moved(entry, listing), Some(Moved::Wider(_))) {
        marks = marks.child(mark(
            icons::ALERT,
            rox_i18n::t!("addons-update-wider-mark"),
            palette::tone_warn(),
        ));
    }
    if !builds_here(entry, &listing.platform) {
        let words = no_build_words(&listing.platform, platforms);
        marks = marks.child(icon_mark(
            ("addons-no-build", ix),
            icons::BAN,
            palette::tone_bad(),
            move |window, cx| {
                let words = words.clone();
                Tooltip::element(move |_, _| div().w(RUNS_TIP_W).child(words.clone()))
                    .build(window, cx)
            },
        ));
    }
    if let Some(words) = unstable_words(entry, &listing.platform) {
        marks = marks.child(icon_mark(
            ("addons-unstable", ix),
            icons::ALERT,
            palette::tone_warn(),
            move |window, cx| {
                let words = words.clone();
                Tooltip::element(move |_, _| div().w(RUNS_TIP_W).child(words.clone()))
                    .build(window, cx)
            },
        ));
    }

    Some(
        marks
            .child(tier_mark(ix, entry, tier, listing))
            .children(system_marks(ix, platforms)),
    )
}

pub(super) enum Moved {
    Wider(Vec<wire::Wider>),
    Changed(Tier),
    Unknown,
}

pub(super) fn moved(entry: &Entry, listing: &Listing) -> Option<Moved> {
    if !listing.updates.contains(&entry.key) {
        return None;
    }
    let now = entry.tier.as_ref()?;

    let Some(Some(was)) = listing.was.get(&entry.key) else {
        return Some(Moved::Unknown);
    };
    match wire::wider(was, now) {
        Some(wider) if !wider.is_empty() => Some(Moved::Wider(wider)),
        Some(_) if was != now => Some(Moved::Changed(was.clone())),
        Some(_) => None,
        None => Some(Moved::Unknown),
    }
}

fn folder_name(key: &str) -> SharedString {
    match key {
        "music" => rox_i18n::t!("settings-plugins-folder-music"),
        "pictures" => rox_i18n::t!("settings-plugins-folder-pictures"),
        "videos" => rox_i18n::t!("settings-plugins-folder-videos"),
        "documents" => rox_i18n::t!("settings-plugins-folder-documents"),
        "downloads" => rox_i18n::t!("settings-plugins-folder-downloads"),
        key => SharedString::from(key.to_string()),
    }
}

fn ask_rows(asks: &wire::Asks) -> Vec<(&'static str, SharedString, SharedString)> {
    let mut rows = Vec::new();

    if asks.network {
        let note = match asks.hosts.len() {
            0 => rox_i18n::t!("settings-plugins-card-ask-network-note"),
            count => {
                let mut hosts = asks.hosts[..count.min(HOSTS_SHOWN)].join(", ");
                if count > HOSTS_SHOWN {
                    hosts = rox_i18n::t!(
                        "addons-hosts-more",
                        hosts = hosts,
                        more = count - HOSTS_SHOWN
                    )
                    .to_string();
                }
                rox_i18n::t!("addons-hosts", hosts = hosts)
            }
        };
        rows.push((
            icons::GLOBE,
            rox_i18n::t!("settings-plugins-card-ask-network"),
            note,
        ));
    }

    let read_only = || rox_i18n::t!("settings-plugins-card-ask-read-note");
    if asks.read.iter().any(|folder| folder == "library") {
        rows.push((
            icons::MUSIC,
            rox_i18n::t!("settings-plugins-card-ask-library"),
            read_only(),
        ));
    }

    let folders: Vec<String> = asks
        .read
        .iter()
        .filter(|folder| *folder != "library")
        .map(|folder| folder_name(folder).to_string())
        .collect();
    if !folders.is_empty() {
        rows.push((
            icons::FOLDER,
            rox_i18n::t!(
                "settings-plugins-card-ask-folders",
                folders = folders.join(", ")
            ),
            read_only(),
        ));
    }

    rows
}

fn ask_row(icon: &'static str, text: SharedString, note: SharedString, tint: Rgba) -> Div {
    div()
        .flex()
        .items_start()
        .gap(tokens::SPACE_SM)
        .child(
            svg()
                .path(icon)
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
                .child(div().text_xs().text_color(palette::text()).child(text))
                .child(
                    div()
                        .text_xs()
                        .text_color(palette::text_muted())
                        .child(note),
                ),
        )
}

pub(super) fn asks_line(asks: &wire::Asks, hosts_unheld: bool) -> SharedString {
    let reach = match (asks.network, asks.hosts.is_empty()) {
        (false, _) => None,
        (true, false) if !hosts_unheld => Some(Reach::Listed),
        (true, _) => Some(Reach::Any),
    };

    sandboxed_line(!asks.read.is_empty(), reach)
}

/// How `entry` runs, in the words its enable card will use.
fn runs_lines(entry: &Entry, tier: &Tier, listing: &Listing) -> Vec<SharedString> {
    let renderer = entry.kind == Kind::Renderer;
    let unavailable = listing.unavailable.as_ref();

    let uses = || match renderer {
        true => rox_i18n::t!("settings-plugins-card-sandboxed-uses"),
        false => rox_i18n::t!("settings-plugins-card-sandboxed-uses-plugin"),
    };

    match (tier, unavailable) {
        (Tier::Sandboxed | Tier::Asks(_), Some(why)) => vec![
            rox_i18n::t!("settings-plugins-card-not-sandboxed"),
            no_sandbox(why, renderer),
        ],
        (Tier::Sandboxed, None) => vec![rox_i18n::t!("settings-plugins-card-sandboxed"), uses()],
        (Tier::Asks(asks), None) => vec![asks_line(asks, listing.hosts_unheld), uses()],
        (Tier::Unconfined, _) => vec![rox_i18n::t!("settings-plugins-card-not-sandboxed")],
        (Tier::Unknown, _) => vec![rox_i18n::t!("addons-runs-unknown")],
    }
}

pub(super) fn runs_block(entry: &Entry, listing: &Listing) -> Option<Div> {
    let tier = entry.tier.as_ref()?;
    let unavailable = listing.unavailable.as_ref();

    let (icon, _, color) = tier_words(tier, unavailable.is_none());
    let strong = tier_tone(tier, unavailable.is_none()) == Tone::Strong;

    let mut lines = runs_lines(entry, tier, listing).into_iter();

    let sentence = div()
        .flex()
        .items_start()
        .gap(tokens::SPACE_SM)
        .child(
            svg()
                .path(icon)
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
                        .text_sm()
                        .text_color(palette::text_bright())
                        .when(strong, |d| d.font_weight(FontWeight::SEMIBOLD))
                        .child(line)
                }))
                .children(
                    lines.map(|line| div().text_xs().text_color(palette::text()).child(line)),
                ),
        );

    let mut block = div()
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
        .child(sentence);

    if let (Some(asks), None) = (tier.asks(), unavailable) {
        block = block
            .child(
                div()
                    .text_xs()
                    .text_color(palette::text_muted())
                    .child(rox_i18n::t!("settings-plugins-card-asks")),
            )
            .children(
                ask_rows(asks)
                    .into_iter()
                    .map(|(icon, text, note)| ask_row(icon, text, note, color)),
            );
    }

    Some(block)
}

pub(super) fn moved_block(moved: Moved) -> Div {
    let warn = palette::tone_warn();
    let line = |said: SharedString| div().text_xs().text_color(palette::text()).child(said);

    match moved {
        Moved::Wider(wider) => {
            let rows = wider.into_iter().map(|wider| {
                let (icon, said) = match wider {
                    wire::Wider::Unconfined => {
                        (icons::SHIELD_OFF, rox_i18n::t!("addons-tier-unconfined"))
                    }
                    wire::Wider::Network => (
                        icons::GLOBE,
                        rox_i18n::t!("settings-plugins-card-ask-network"),
                    ),
                    wire::Wider::Hosts => (icons::GLOBE, rox_i18n::t!("addons-wider-hosts")),
                    wire::Wider::Read(folder) if folder == "library" => (
                        icons::MUSIC,
                        rox_i18n::t!("settings-plugins-card-ask-library"),
                    ),
                    wire::Wider::Read(folder) => (
                        icons::FOLDER,
                        rox_i18n::t!(
                            "settings-plugins-card-ask-folders",
                            folders = folder_name(&folder).to_string()
                        ),
                    ),
                };
                mark(icon, said, warn)
            });

            div()
                .flex()
                .flex_col()
                .gap(px(2.))
                .child(
                    div()
                        .flex()
                        .items_center()
                        .gap(tokens::SPACE_XS)
                        .text_xs()
                        .text_color(warn)
                        .child(svg().path(icons::ALERT).size(px(12.)).text_color(warn))
                        .child(rox_i18n::t!("addons-update-wider")),
                )
                .children(rows.map(|row| row.pl(tokens::SPACE_MD)))
        }

        Moved::Changed(was) => {
            let (_, was, _) = tier_words(&was, true);
            div().child(line(rox_i18n::t!(
                "addons-update-changed",
                was = was.to_string()
            )))
        }

        Moved::Unknown => div().child(line(rox_i18n::t!("addons-update-uncompared"))),
    }
}

pub(super) fn systems(platforms: &[String]) -> Vec<&str> {
    let mut systems = Vec::new();
    for key in platforms {
        let system = key.split('-').next().unwrap_or(key);
        if !systems.contains(&system) {
            systems.push(system);
        }
    }

    systems
}

pub(super) fn system_name(system: &str) -> &str {
    match system {
        "linux" => "Linux",
        "macos" => "macOS",
        "windows" => "Windows",
        system => system,
    }
}

fn system_icon(system: &str) -> &'static str {
    match system {
        "linux" => icons::PLATFORM_LINUX,
        "macos" => icons::PLATFORM_MACOS,
        "windows" => icons::PLATFORM_WINDOWS,
        _ => icons::APP_WINDOW,
    }
}

fn system_mark(system: &str) -> Svg {
    svg()
        .path(system_icon(system))
        .size(px(12.))
        .flex_none()
        .text_color(palette::text_muted())
}

/// A row names each system once, whatever its processors. The details name those too.
fn system_marks(ix: usize, platforms: &[String]) -> Option<Stateful<Div>> {
    let systems = systems(platforms);
    if systems.is_empty() {
        return None;
    }

    let names: Vec<&str> = systems.iter().map(|system| system_name(system)).collect();
    let tip = rox_i18n::t!("addons-runs-on", platforms = names.join(", "));

    Some(
        div()
            .id(("addons-systems", ix))
            .flex()
            .items_center()
            .gap(px(4.))
            .children(systems.into_iter().map(system_mark))
            .tooltip(move |window, cx| Tooltip::new(tip.clone()).build(window, cx)),
    )
}

pub(super) fn platform_list(platforms: &[String]) -> Div {
    div()
        .flex()
        .flex_wrap()
        .gap_x(tokens::SPACE_SM)
        .gap_y(px(2.))
        .children(platforms.iter().map(|key| {
            let system = key.split('-').next().unwrap_or(key);

            div()
                .flex()
                .items_center()
                .gap(px(4.))
                .child(system_mark(system))
                .child(SharedString::from(platform_name(key)))
        }))
}

pub(super) fn no_build_words(here: &str, builds: &[String]) -> SharedString {
    let here = platform_name(here);
    if builds.is_empty() {
        return rox_i18n::t!("addons-no-build-none", platform = here);
    }

    let builds: Vec<String> = builds.iter().map(|key| platform_name(key)).collect();
    rox_i18n::t!(
        "addons-no-build-why",
        platform = here,
        platforms = builds.join(", ")
    )
}

/// What to know before running it here. None where it works, and where it has no build at all.
pub(super) fn unstable_words(entry: &Entry, here: &str) -> Option<SharedString> {
    let note = entry
        .unstable
        .get(here)
        .filter(|_| builds_here(entry, here))?;
    let system = here.split('-').next().unwrap_or(here);

    Some(rox_i18n::t!(
        "addons-unstable",
        platform = system_name(system).to_string(),
        note = note.clone()
    ))
}

pub(super) fn platform_name(key: &str) -> String {
    let (os, arch) = key.split_once('-').unwrap_or((key, ""));
    let os = system_name(os);
    let arch = match arch {
        "x86_64" => "x86-64",
        "aarch64" => "ARM",
        arch => arch,
    };

    match arch.is_empty() {
        true => os.to_string(),
        false => format!("{os} ({arch})"),
    }
}

pub(super) fn bar(fraction: f32) -> Div {
    div()
        .h(px(4.))
        .w_full()
        .rounded(px(2.))
        .bg(palette::bg_root())
        .child(
            div()
                .h_full()
                .rounded(px(2.))
                .w(relative(fraction.clamp(0.0, 1.0)))
                .bg(palette::accent()),
        )
}

pub(super) fn link_view(link: Link) -> AnyElement {
    let url = link.url;

    div()
        .flex()
        .items_center()
        .gap(px(2.))
        .text_color(palette::accent())
        .underline()
        .cursor_pointer()
        .hover(|d| d.text_color(palette::accent_hover()))
        .on_mouse_down(MouseButton::Left, move |_, _, cx: &mut App| {
            rox_core::desktop::open_url(cx, "addons: open link", &url)
        })
        .child(SharedString::from(link.host))
        .child(Icon::default().path(icons::EXTERNAL_LINK).xsmall())
        .into_any_element()
}
