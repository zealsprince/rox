//! Exporting a workspace, for every window that offers it: the details that go in the file, the
//! choice of taking screenshots along, the save dialog, and the write. Each window draws its own dialog around [`Form`].

use gpui::{
    AnyWindowHandle, App, Context, Div, Entity, Pixels, SharedString, Window, div, prelude::*, px,
};
use gpui_component::Sizable as _;
use gpui_component::input::{Input, InputState};
use rox_core::settings::{Settings, WorkspaceBundle, WorkspaceMeta, roxw, safe_file_stem};
use rox_design::{palette, tokens};
use rox_package::preview::Theme;
use rox_panel_api::panel::{self, Tone};
use rox_panel_api::toast::Toast;
use rox_panel_kit::PlaceholderKey as _;
use rox_panel_kit::ui::dialog_button;

use crate::previews::{self, Pictures};
use crate::workspace_details::{self, Fields};
use crate::workspaces::{self, Origin};

const SIZE_WARN: u64 = 4 * 1024 * 1024;

/// What goes in the file.
pub(crate) enum Source {
    /// A saved or shipped workspace, as it was last saved.
    Stored(Origin),
    /// The look on screen, with whatever changed since it was last saved.
    Running(Box<WorkspaceBundle>),
}

pub(crate) struct Capture {
    both: bool,
    light: String,
    dark: String,
}

impl Capture {
    fn caption(&self, mut pictures: Pictures) -> Pictures {
        for (picture, _) in &mut pictures {
            let typed = match picture.theme {
                Some(Theme::Light) => &self.light,
                Some(Theme::Dark) => &self.dark,
                None => continue,
            };
            picture.caption =
                rox_package::text::plain(typed.trim(), rox_package::preview::CAPTION_MAX, false);
        }
        pictures
    }
}

/// What the exported file calls itself and says about itself.
#[derive(Clone, Default)]
pub(crate) struct Details {
    pub(crate) name: String,
    pub(crate) meta: WorkspaceMeta,
    /// The file is a new workspace that credits the one it came from, and leaves that one's
    /// dates, pictures and saved details alone.
    pub(crate) forked: bool,
    /// The author to start the next workspace with, when the one typed is the user's.
    pub(crate) sign_as: Option<String>,
}

/// One set of fields: a workspace's own details, or those of a fork of it.
struct Card {
    named: Entity<InputState>,
    fields: Fields,
}

impl Card {
    fn new<P: 'static>(
        name: &str,
        meta: &WorkspaceMeta,
        window: &mut Window,
        cx: &mut Context<P>,
    ) -> Card {
        let named = cx.new(|cx| {
            InputState::new(window, cx)
                .placeholder_key("workspace-dialog-workspace-name-placeholder", window, cx)
                .default_value(name.to_string())
        });

        Card {
            named,
            fields: Fields::new(meta, window, cx),
        }
    }
}

/// Whose work an export is.
#[derive(Clone, Copy, Debug, PartialEq)]
enum Whose {
    Mine,
    /// It names an author rox doesn't know to be the user, or to be anyone else.
    Unsure,
    Theirs,
}

impl Whose {
    /// `foreign` is a workspace that came with rox or from Add-ons. `me` is the author last
    /// signed with.
    fn of(author: &str, me: &str, foreign: bool) -> Whose {
        match (author.trim(), me.trim()) {
            _ if foreign => Whose::Theirs,
            ("", _) => Whose::Mine,
            (author, me) if author == me => Whose::Mine,
            (_, "") => Whose::Unsure,
            _ => Whose::Theirs,
        }
    }
}

/// The details that go in the file, whether it carries screenshots, and what they're captioned.
pub(crate) struct Form {
    /// The workspace being exported, whatever name the file is given.
    pub(crate) name: String,
    meta: WorkspaceMeta,
    /// It has a copy of its own that keeps what's typed.
    saved: bool,
    own: Card,
    /// Fresh details, for a workspace that can be somebody else's.
    fork: Option<Card>,
    forked: bool,
    /// An export was asked for without a name.
    unnamed: bool,
    /// Whether the window shows this workspace and can be captured.
    pub(crate) pictures: bool,
    both: bool,
    light: Entity<InputState>,
    dark: Entity<InputState>,
}

/// Finds the form again in the window it's drawn in.
pub(crate) type FormOf<P> = fn(&mut P) -> Option<&mut Form>;

impl Form {
    pub(crate) fn new<P: 'static>(
        bundle: &WorkspaceBundle,
        pictures: bool,
        window: &mut Window,
        cx: &mut Context<P>,
    ) -> Form {
        let me = Settings::load().workspace_author;
        let (saved, foreign) = match workspaces::resolve_with_origin(&bundle.name) {
            Some((_, Origin::Saved(path))) => {
                (true, crate::addons::installed_from(&path).is_some())
            }
            Some((_, Origin::Shipped(_))) => (false, true),
            None => (false, false),
        };
        let whose = Whose::of(&bundle.meta.author, &me, foreign);

        let mut meta = bundle.meta.clone();
        if meta.author.trim().is_empty() {
            meta.author.clone_from(&me);
        }
        let own = Card::new(&bundle.name, &meta, window, cx);
        let fork = (whose != Whose::Mine).then(|| {
            let fresh = WorkspaceMeta {
                author: me,
                ..WorkspaceMeta::default()
            };
            Card::new("", &fresh, window, cx)
        });

        let mut caption = || {
            cx.new(|cx| {
                InputState::new(window, cx).placeholder_key(
                    "previews-export-caption-placeholder",
                    window,
                    cx,
                )
            })
        };

        Form {
            name: bundle.name.clone(),
            meta: bundle.meta.clone(),
            saved,
            own,
            fork,
            forked: whose == Whose::Theirs,
            unnamed: false,
            pictures,
            both: false,
            light: caption(),
            dark: caption(),
        }
    }

    fn card(&self) -> &Card {
        match &self.fork {
            Some(fork) if self.forked => fork,
            _ => &self.own,
        }
    }

    /// Whether it can go out as it stands. A fork needs a name of its own, so a missing one is
    /// asked for in the dialog.
    pub(crate) fn ready(&mut self, window: &mut Window, cx: &mut App) -> bool {
        let named = self.card().named.clone();
        self.unnamed = self.forked && named.read(cx).value().trim().is_empty();
        if self.unnamed {
            named.update(cx, |named, cx| named.focus(window, cx));
        }

        !self.unnamed
    }

    pub(crate) fn details(&self, cx: &App) -> Details {
        let card = self.card();
        let typed = card.named.read(cx).value().trim().to_string();
        let base = match self.forked {
            true => WorkspaceMeta::default(),
            false => self.meta.clone(),
        };
        let meta = card.fields.typed(&base, cx);

        Details {
            name: match typed.is_empty() {
                true => self.name.clone(),
                false => typed,
            },
            forked: self.forked,
            sign_as: (!meta.author.is_empty() && meta.author != base.author)
                .then(|| meta.author.clone()),
            meta,
        }
    }

    /// What it started from: the workspace itself for a fork, or the one it says it's a fork of.
    fn source(&self) -> Option<SharedString> {
        match self.forked {
            true => workspace_details::source(&self.meta.forked(&self.name)),
            false => workspace_details::source(&self.meta),
        }
    }

    /// The button that takes no screenshot.
    pub(crate) fn plain_label(&self) -> SharedString {
        match self.pictures {
            true => rox_i18n::t!("previews-export-plain"),
            false => rox_i18n::t!("workspace-dialog-export"),
        }
    }

    pub(crate) fn capture(&self, cx: &App) -> Capture {
        Capture {
            both: self.both,
            light: self.light.read(cx).value().to_string(),
            dark: self.dark.read(cx).value().to_string(),
        }
    }

    pub(crate) fn rows<P: 'static>(&self, form: FormOf<P>, cx: &mut Context<P>) -> Div {
        let now = previews::current_theme();
        let caption = |theme: Theme, input: &Entity<InputState>| {
            let label = match theme {
                Theme::Light => "previews-export-caption-light",
                Theme::Dark => "previews-export-caption-dark",
            };
            (self.both || theme == now).then(|| {
                panel::setting_row(
                    rox_i18n::t!(label),
                    None,
                    Input::new(input).small().w(px(200.)),
                )
            })
        };

        let rows = div()
            .flex()
            .flex_col()
            .gap(tokens::SPACE_SM)
            .children(self.fork.is_some().then(|| {
                panel::setting_row(
                    rox_i18n::t!("workspace-export-fork"),
                    Some(rox_i18n::t!("workspace-export-fork.description")),
                    panel::toggle(
                        self.forked,
                        move |this: &mut P, on, cx| {
                            if let Some(form) = form(this) {
                                form.forked = on;
                                form.unnamed = false;
                            }
                            cx.notify();
                        },
                        cx,
                    ),
                )
            }))
            .children(self.source().map(|source| div().text_sm().child(source)))
            .child(workspace_details::field_row(
                rox_i18n::t!("workspace-export-name"),
                &self.card().named,
            ))
            .children(self.unnamed.then(|| {
                beside_fields(rox_i18n::t!("workspace-export-unnamed"))
                    .text_color(palette::tone_bad())
            }))
            .children(self.card().fields.rows());
        if !self.pictures {
            return rows;
        }

        rows.child(div().h(px(1.)).my(tokens::SPACE_XS).bg(palette::border()))
            .child(
                div()
                    .text_xs()
                    .text_color(palette::text_muted())
                    .child(rox_i18n::t!("previews-export-body")),
            )
            .child(panel::setting_row(
                rox_i18n::t!("previews-export-both"),
                None,
                panel::toggle(
                    self.both,
                    move |this: &mut P, on, cx| {
                        if let Some(form) = form(this) {
                            form.both = on;
                        }
                        cx.notify();
                    },
                    cx,
                ),
            ))
            .children(caption(Theme::Light, &self.light))
            .children(caption(Theme::Dark, &self.dark))
    }
}

/// A line under the fields, in line with what's typed.
fn beside_fields(text: SharedString) -> Div {
    div()
        .pl(workspace_details::LABEL_WIDTH + tokens::SPACE_MD)
        .text_xs()
        .text_color(palette::text_muted())
        .child(text)
}

pub(crate) const WIDTH: Pixels = px(480.);

/// The dialog's text and fields.
pub(crate) fn body<P: 'static>(form: &Form, form_of: FormOf<P>, cx: &mut Context<P>) -> Div {
    div()
        .flex()
        .flex_col()
        .gap(tokens::SPACE_MD)
        .child(div().child(match form.name.trim() {
            "" => rox_i18n::t!("previews-export-title-unnamed"),
            name => rox_i18n::t!(
                "previews-export-title",
                name = workspaces::display_title(name)
            ),
        }))
        .child(div().text_xs().text_color(palette::text_muted()).child(
            match form.saved && !form.forked {
                true => rox_i18n::t!("workspace-export-body"),
                false => rox_i18n::t!("workspace-export-body-once"),
            },
        ))
        .child(form.rows(form_of, cx))
}

/// The dialog's buttons. `export` is told whether to take screenshots.
pub(crate) fn footer<P: 'static>(
    form: &Form,
    cancel: impl Fn(&mut P, &mut Window, &mut Context<P>) + 'static,
    export: impl Fn(&mut P, bool, &mut Window, &mut Context<P>) + Clone + 'static,
    cx: &mut Context<P>,
) -> Div {
    let plain = export.clone();

    div()
        .flex()
        .flex_row()
        .flex_wrap()
        .justify_end()
        .gap(tokens::SPACE_SM)
        .child(dialog_button(
            rox_i18n::t!("workspace-dialog-cancel"),
            false,
            cx.listener(move |this, _, window, cx| cancel(this, window, cx)),
        ))
        .child(dialog_button(
            form.plain_label(),
            !form.pictures,
            cx.listener(move |this, _, window, cx| plain(this, false, window, cx)),
        ))
        .children(form.pictures.then(|| {
            dialog_button(
                rox_i18n::t!("previews-export-capture"),
                true,
                cx.listener(move |this, _, window, cx| export(this, true, window, cx)),
            )
        }))
}

/// Asks where the file goes, takes the screenshots, then writes it. `asked_by` names the window
/// in the log.
pub(crate) fn start(
    name: &str,
    source: Source,
    details: Details,
    capture: Option<Capture>,
    asked_by: &str,
    toast_on: AnyWindowHandle,
    cx: &mut App,
) {
    let home = dirs::home_dir().unwrap_or_default();
    let file = format!(
        "{}.{}",
        safe_file_stem(&details.name, "workspace"),
        roxw::EXT
    );
    let name = name.to_string();
    let label = details.name.clone();
    let rx = rox_core::desktop::prompt_for_new_path(
        cx,
        &format!("{asked_by}: export workspace"),
        &home,
        Some(file.as_str()),
    );

    cx.spawn(async move |cx| {
        let Ok(Ok(Some(path))) = rx.await else {
            return;
        };

        let pictures = match capture {
            Some(capture) => {
                let taking = cx.update(|cx| previews::capture_look(capture.both, cx));
                let taken = match taking {
                    Ok(task) => task.await,
                    Err(e) => Err(e.to_string()),
                };
                match taken {
                    Ok(pictures) => capture.caption(pictures),
                    Err(e) => {
                        log::warn!("workspace {label:?}: capturing a preview: {e}");
                        let toast = Toast::new(Tone::Bad, e)
                            .title(rox_i18n::t!("previews-export-failed"));
                        cx.update(|cx| toast.post(toast_on, cx)).ok();
                        return;
                    }
                }
            }
            None => Vec::new(),
        };
        let count = pictures.len();

        let target = path.clone();
        let exporting = {
            cx.background_executor().spawn(async move {
                let written = match source {
                    Source::Stored(origin) => {
                        workspaces::export_to(&name, &origin, &target, Some(&details), pictures)
                    }
                    Source::Running(bundle) => {
                        workspaces::export_running(*bundle, &target, &details, pictures)
                    }
                }?;

                // The workspace keeps what was typed, so the next export starts from it. A fork's
                // details aren't the source's.
                if !details.forked {
                    workspaces::save_details(&name, &details.meta);
                }
                if let Some(author) = details.sign_as {
                    workspaces::sign_as(author);
                }
                Ok::<u64, String>(written)
            })
        };
        let written = match exporting.await {
            Ok(written) => written,
            Err(e) => {
                log::warn!("workspace {label:?}: exporting to {}: {e}", path.display());
                return;
            }
        };

        if count > 0 {
            // An unnamed look takes its file's name when it's imported.
            let named = match label.trim() {
                "" => path.file_stem().unwrap_or_default().to_string_lossy(),
                name => name.into(),
            };
            let toast = Toast::new(
                Tone::Good,
                rox_i18n::t!("previews-exported", name = named.as_ref(), count = count as u64),
            );
            cx.update(|cx| toast.post(toast_on, cx)).ok();
        }
        if written > SIZE_WARN {
            log::warn!(
                "workspace {label:?}: exported at {:.1} MiB, heavier than a look usually runs. Its assets ride inside the archive.",
                written as f64 / (1024.0 * 1024.0)
            );
        }
    })
    .detach();
}

#[cfg(test)]
mod tests {
    use super::*;
    use rox_package::preview::{CAPTION_MAX, Preview};

    fn taken(theme: Option<Theme>) -> (Preview, Vec<u8>) {
        let preview = Preview {
            file: "previews/shot.png".into(),
            theme,
            ..Preview::default()
        };
        (preview, Vec::new())
    }

    #[test]
    fn somebody_elses_workspace_goes_out_as_a_fork() {
        // Shipped and Add-ons ones, whoever signed them.
        assert_eq!(Whose::of("Nova", "", true), Whose::Theirs);
        assert_eq!(Whose::of("Nova", "Nova", true), Whose::Theirs);

        assert_eq!(Whose::of("Nova", "Sam", false), Whose::Theirs);
        assert_eq!(Whose::of("Sam ", "Sam", false), Whose::Mine);
        assert_eq!(Whose::of("", "Sam", false), Whose::Mine);
        assert_eq!(Whose::of("Nova", "", false), Whose::Unsure);
    }

    #[test]
    fn each_picture_takes_the_caption_typed_for_its_theme() {
        let capture = Capture {
            both: true,
            light: "  A sunny\nmorning  ".into(),
            dark: "x".repeat(CAPTION_MAX + 20),
        };

        let pictures = capture.caption(vec![
            taken(Some(Theme::Light)),
            taken(Some(Theme::Dark)),
            taken(None),
        ]);

        assert_eq!(pictures[0].0.caption, "A sunny morning");
        assert!(pictures[1].0.caption.chars().count() <= CAPTION_MAX);
        assert!(pictures[1].0.caption.ends_with("..."));
        assert!(pictures[2].0.caption.is_empty());
    }
}
