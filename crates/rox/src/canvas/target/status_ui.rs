use super::*;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Readiness {
    Ready,
    Off,
    Broken,
}

impl Readiness {
    pub(crate) fn of(id: &str) -> Readiness {
        Readiness::of_refusal(renderers::refusal(id))
    }

    pub(crate) fn of_refusal(refusal: Option<Refused>) -> Readiness {
        match refusal {
            Some(Refused::Off | Refused::NotApproved | Refused::Tier) => Readiness::Off,
            Some(Refused::Missing | Refused::Broken(_) | Refused::NotRenderer) => Readiness::Broken,
            Some(Refused::Stopped | Refused::Size | Refused::Start(_) | Refused::NoProgram(_))
            | None => Readiness::Ready,
        }
    }
}

/// The renderers, then whatever other programs on this computer are sending.
pub(crate) fn renderer_choices(renderers: &[renderers::Renderer]) -> Vec<Choice> {
    renderers
        .iter()
        .map(|renderer| Choice {
            owner: owner_of(&renderer.id),
            label: renderer_label(renderer),
            ready: Readiness::of(&renderer.id),
        })
        .chain(share_choices())
        .collect()
}

#[derive(Clone, Debug)]
pub(crate) struct Choice {
    pub(crate) owner: String,
    pub(crate) label: String,
    pub(crate) ready: Readiness,
}

impl Choice {
    pub(crate) fn shown(&self) -> SharedString {
        let label = self.label.as_str();
        match self.ready {
            Readiness::Ready => SharedString::from(label.to_string()),
            Readiness::Off => rox_i18n::t!("canvas-target-renderer-off", label = label),
            Readiness::Broken => rox_i18n::t!("canvas-target-renderer-broken", label = label),
        }
    }
}

/// What a picker shows for the saved owner when it isn't among the choices now.
pub(crate) fn absent_label(owner: &str) -> SharedString {
    if let Some(id) = share_id(owner) {
        return rox_i18n::t!("canvas-target-share-absent", name = id.to_string());
    }

    match renderer_id(owner) {
        Some(id) => rox_i18n::t!("canvas-target-not-installed", id = id),
        None => rox_i18n::t!("canvas-target-renderer-none"),
    }
}

pub(crate) fn renderer_label(renderer: &renderers::Renderer) -> String {
    match renderer.label.trim().is_empty() {
        true => renderer.name.clone(),
        false => renderer.label.clone(),
    }
}

pub(crate) fn status_words(id: Option<&str>, status: &Status) -> SharedString {
    if let Status::Held(held) = status {
        return held.words();
    }

    let never = matches!(status, Status::Stopped(Some(Refused::NotApproved)))
        && id.is_some_and(renderers::never_approved);

    if let (Status::Stopped(Some(Refused::Missing)), Some(id)) = (status, id) {
        let need = crate::needs::missing(id);
        return rox_i18n::t!("canvas-target-needs", need = need.words.to_string());
    }

    let reason = worded(status, never);
    let said = match status {
        Status::Stopped(None | Some(Refused::Stopped)) => {
            id.map(renderers::last_words).unwrap_or_default()
        }
        _ => Vec::new(),
    };

    with_words(reason, &said)
}

fn with_words(reason: SharedString, said: &[String]) -> SharedString {
    match said.is_empty() {
        true => reason,
        false => rox_i18n::t!(
            "canvas-target-last-words",
            reason = reason.to_string(),
            words = said.join(" / ")
        ),
    }
}

pub(super) fn worded(status: &Status, never: bool) -> SharedString {
    match status {
        Status::Stopped(Some(Refused::NotApproved)) if never => {
            rox_i18n::t!("canvas-target-refused-never")
        }
        Status::Starting(None) => rox_i18n::t!("canvas-target-starting"),
        Status::Starting(Some(why)) => {
            rox_i18n::t!("canvas-target-retrying", error = why.as_str())
        }
        Status::Running => rox_i18n::t!("canvas-target-running"),
        Status::Paused => rox_i18n::t!("canvas-target-paused"),
        Status::Resting => rox_i18n::t!("canvas-target-resting"),
        Status::Stopped(None) => rox_i18n::t!("canvas-target-stopped"),
        Status::Held(held) => held.words(),
        Status::Stopped(Some(refused)) => match refused {
            Refused::Missing => rox_i18n::t!("canvas-target-refused-missing"),
            Refused::Broken(_) => rox_i18n::t!("canvas-target-refused-broken"),
            Refused::NotRenderer => rox_i18n::t!("canvas-target-refused-not-renderer"),
            Refused::NotApproved => rox_i18n::t!("canvas-target-refused-not-approved"),
            Refused::Tier => rox_i18n::t!("canvas-target-refused-tier"),
            Refused::Off => rox_i18n::t!("canvas-target-refused-off"),
            Refused::Stopped => rox_i18n::t!("canvas-target-refused-stopped"),
            Refused::NoProgram(programs) => rox_i18n::t!(
                "canvas-target-refused-no-program",
                count = programs.len() as u64,
                programs = programs.join(", ")
            ),
            Refused::Size => rox_i18n::t!(
                "canvas-target-refused-size",
                min_width = *renderers::WIDTHS.start() as u64,
                min_height = *renderers::HEIGHTS.start() as u64,
                max_width = *renderers::WIDTHS.end() as u64,
                max_height = *renderers::HEIGHTS.end() as u64
            ),
            Refused::Start(why) => {
                rox_i18n::t!("canvas-target-refused-start", error = why.as_str())
            }
        },
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Fix {
    SwitchOn,
    /// Agree to show another program's picture here.
    Agree,
    Settings,
    StartAgain,
    Addons,
}

pub(crate) fn status_fix(id: Option<&str>, status: &Status) -> Option<Fix> {
    match status {
        Status::Held(held) => held.fix(),
        Status::Stopped(Some(Refused::Off | Refused::NotApproved | Refused::Tier)) => {
            Some(Fix::SwitchOn)
        }
        Status::Stopped(Some(Refused::Missing)) => match id.map(crate::needs::missing) {
            Some(need) if need.act.is_some() => Some(Fix::Addons),
            _ => Some(Fix::Settings),
        },
        Status::Stopped(Some(
            Refused::Broken(_) | Refused::NotRenderer | Refused::NoProgram(_),
        )) => Some(Fix::Settings),
        Status::Stopped(None | Some(Refused::Stopped | Refused::Start(_))) => Some(Fix::StartAgain),
        _ => None,
    }
}

fn fix_words(fix: Fix) -> (SharedString, &'static str, &'static str) {
    match fix {
        Fix::SwitchOn => (
            rox_i18n::t!("canvas-target-switch-on"),
            icons::POWER,
            "canvas-target-switch-on",
        ),
        Fix::Agree => (
            rox_i18n::t!("canvas-target-share-agree"),
            icons::CAST,
            "canvas-target-share-agree",
        ),
        Fix::Settings => (
            rox_i18n::t!("canvas-target-open-settings"),
            icons::SETTINGS,
            "canvas-target-open-settings",
        ),
        Fix::StartAgain => (
            rox_i18n::t!("canvas-target-start-again"),
            icons::REFRESH_CW,
            "canvas-target-start-again",
        ),
        Fix::Addons => (
            rox_i18n::t!("need-find"),
            icons::DOWNLOAD,
            "canvas-target-find",
        ),
    }
}

/// Switch On only raises the card: the card's own Switch On is what approves.
pub(crate) fn fix_button<P: 'static>(
    fix: Fix,
    press: impl Fn(&mut P, Fix, &mut Window, &mut Context<P>) + 'static,
    cx: &mut Context<P>,
) -> AnyElement {
    let (label, icon, key) = fix_words(fix);

    rox_panel_kit::ui::small_button(
        label,
        icon,
        false,
        cx.listener(move |this, _, window, cx| press(this, fix, window, cx)),
    )
    .keyed(key)
    .into_any_element()
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Ask {
    Pick,
    Fix(Fix),
}

#[derive(Clone, Debug)]
pub(crate) struct Prompt {
    pub(crate) words: SharedString,
    pub(crate) ask: Option<Ask>,
}

pub(crate) fn prompt_for(
    id: Option<&str>,
    status: Option<&Status>,
    installed: bool,
) -> Option<Prompt> {
    match status {
        None if !installed && id.is_some() => {
            let missing = Status::Stopped(Some(Refused::Missing));
            Some(Prompt {
                words: status_words(id, &missing),
                ask: status_fix(id, &missing).map(Ask::Fix),
            })
        }
        None if !installed => Some(Prompt {
            words: rox_i18n::t!("canvas-target-panel-none"),
            ask: Some(Ask::Fix(Fix::Settings)),
        }),
        None => Some(Prompt {
            words: rox_i18n::t!("canvas-target-panel-empty"),
            ask: Some(Ask::Pick),
        }),
        Some(status @ (Status::Stopped(_) | Status::Starting(Some(_)) | Status::Held(_))) => {
            Some(Prompt {
                words: status_words(id, status),
                ask: status_fix(id, status).map(Ask::Fix),
            })
        }
        Some(_) => None,
    }
}

impl Ask {
    fn words(self) -> (SharedString, &'static str, &'static str) {
        match self {
            Ask::Pick => (
                rox_i18n::t!("canvas-target-panel-pick"),
                icons::MONITOR_PLAY,
                "canvas-target-pick",
            ),
            Ask::Fix(fix) => fix_words(fix),
        }
    }
}

pub(crate) fn ask_button<P: 'static>(
    ask: Ask,
    press: impl Fn(&mut P, Ask, &mut Window, &mut Context<P>) + 'static,
    cx: &mut Context<P>,
) -> AnyElement {
    let (label, icon, key) = ask.words();

    rox_panel_kit::ui::small_button(
        label,
        icon,
        false,
        cx.listener(move |this, _, window, cx| press(this, ask, window, cx)),
    )
    .keyed(key)
    .into_any_element()
}

const PROMPT_ICON_MIN: f32 = 140.;

const PROMPT_MAX_W: f32 = 320.;

pub(super) fn prompt_box(
    corners: &[[f32; 2]; 4],
    prompt: Prompt,
    press: Option<impl Fn(&gpui::MouseDownEvent, &mut Window, &mut App) + 'static>,
) -> AnyElement {
    let (origin, extent) = bbox(corners);
    let action = prompt.ask.map(Ask::words);

    let card = div()
        .id("canvas-target-prompt")
        .flex()
        .flex_col()
        .items_center()
        .gap(tokens::SPACE_XS)
        .w(px((extent[0] - 16.).clamp(0., PROMPT_MAX_W)))
        .px(tokens::SPACE_MD)
        .py(tokens::SPACE_SM)
        .rounded(tokens::RADIUS)
        .bg(palette::alpha(palette::bg_menu_opaque(), 0xd8))
        .border_1()
        .border_color(palette::border())
        .when(extent[1] >= PROMPT_ICON_MIN, |d| {
            d.child(
                svg()
                    .path(icons::MONITOR_PLAY)
                    .size(px(20.))
                    .flex_none()
                    .text_color(palette::text_muted()),
            )
        })
        .child(
            div()
                .w_full()
                .text_sm()
                .text_center()
                .text_color(palette::text_muted())
                .child(prompt.words),
        )
        .when_some(action, |d, (label, icon, _)| {
            d.child(
                div()
                    .w_full()
                    .flex()
                    .flex_row()
                    .items_center()
                    .justify_center()
                    .gap(tokens::SPACE_XS)
                    .text_xs()
                    .text_color(palette::accent())
                    .child(
                        svg()
                            .path(icon)
                            .size(px(12.))
                            .flex_none()
                            .text_color(palette::accent()),
                    )
                    .child(div().min_w_0().text_center().child(label)),
            )
        })
        .when_some(press, |d, press| {
            d.cursor_pointer()
                .hover(|d| d.bg(palette::bg_menu_opaque()))
                .on_mouse_down(gpui::MouseButton::Left, move |event, window, cx| {
                    cx.stop_propagation();
                    press(event, window, cx);
                })
        });

    div()
        .absolute()
        .left(px(origin[0]))
        .top(px(origin[1]))
        .w(px(extent[0]))
        .h(px(extent[1]))
        .overflow_hidden()
        .flex()
        .items_center()
        .justify_center()
        .child(card)
        .into_any_element()
}
