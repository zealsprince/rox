//! A document from outside is untrusted: opening one lists it and asks, and nothing runs.

use std::path::{Path, PathBuf};
use std::sync::{Mutex, OnceLock, PoisonError};

use gpui::{AnyWindowHandle, App, Context, SharedString, Window};
use rox_library::open_files::Document;
use rox_panel_api::panel;
use rox_panel_api::toast::Toast;
use rox_plugins::kind::{self, Kind, Wrong};
use rox_plugins::package;
use rox_services::plugins as host;

use crate::workspace::Workspace;

static PENDING: Mutex<Vec<Document>> = Mutex::new(Vec::new());

static OBJECT_HANDLER: OnceLock<fn(PathBuf, &mut App)> = OnceLock::new();
static LINK_HANDLER: OnceLock<fn(&str, &mut App)> = OnceLock::new();

pub(crate) fn open(documents: Vec<Document>, cx: &mut App) {
    if documents.is_empty() {
        return;
    }

    if rox_panel_api::windows::front_workspace(cx).is_none() {
        PENDING
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .extend(documents);
        return;
    }

    crate::workspace::with_front_workspace(cx, move |ws, window, cx| {
        open_in(ws, documents, window, cx);
    });
}

pub(crate) fn drain(cx: &mut App) {
    let pending = std::mem::take(&mut *PENDING.lock().unwrap_or_else(PoisonError::into_inner));
    open(pending, cx);
}

pub(crate) fn open_in(
    ws: &mut Workspace,
    documents: Vec<Document>,
    window: &mut Window,
    cx: &mut Context<Workspace>,
) {
    for document in documents {
        match document {
            Document::Workspace(path) => ws.import_workspace_file(path, window, cx),

            Document::Package(path) => install_package(path, window.window_handle(), cx),

            // Deferred: a handler reaches into the canvas, and this runs inside its update.
            Document::Object(path) => match OBJECT_HANDLER.get().copied() {
                Some(handler) => cx.defer(move |cx| handler(path, cx)),
                None => log::info!("documents: nothing opens objects yet: {}", path.display()),
            },

            Document::Link(link) => match LINK_HANDLER.get().copied() {
                Some(handler) => cx.defer(move |cx| handler(&link, cx)),
                None => log::info!("documents: nothing opens links yet: {link}"),
            },
        }
    }
}

pub(crate) fn set_object_handler(handler: fn(PathBuf, &mut App)) {
    let _ = OBJECT_HANDLER.set(handler);
}

pub(crate) fn set_link_handler(handler: fn(&str, &mut App)) {
    let _ = LINK_HANDLER.set(handler);
}

pub(crate) fn open_object(path: PathBuf, cx: &mut App) {
    crate::workspace::with_front_workspace(cx, move |ws, window, cx| {
        let name = match crate::objects::install(&path) {
            Ok(name) => name,
            Err(e) => {
                log::warn!("documents: installing {}: {e}", path.display());
                Toast::new(panel::Tone::Bad, e)
                    .title(rox_i18n::t!(
                        "canvas-object-add-failed",
                        file = file_name(&path)
                    ))
                    .show(window, cx);
                return;
            }
        };

        match crate::objects::canvas_for(ws, cx) {
            // Outside this update: placing reaches into the workspace, which gpui refuses.
            Some(canvas) => window.defer(cx, move |window, cx| {
                canvas.update(cx, |canvas, cx| {
                    crate::objects::offer(canvas, &name, window, cx)
                })
            }),
            None => Toast::new(
                panel::Tone::Info,
                rox_i18n::t!("canvas-object-needs-canvas", name = name.as_str()),
            )
            .show(window, cx),
        }
    });
}

pub(crate) fn installed_page(kind: Kind) -> &'static str {
    match kind {
        Kind::Renderer => crate::panels::canvas::RENDERERS_PAGE,
        Kind::Plugin => "settings-page-plugins",
    }
}

pub(crate) fn package_reason(why: &str) -> SharedString {
    match kind::refused(why) {
        Some((Kind::Plugin, Wrong::File)) => rox_i18n::t!("package-wrong-file-plugin"),
        Some((Kind::Renderer, Wrong::File)) => rox_i18n::t!("package-wrong-file-renderer"),
        Some((Kind::Plugin, Wrong::Folder)) => rox_i18n::t!("package-wrong-folder-plugin"),
        Some((Kind::Renderer, Wrong::Folder)) => rox_i18n::t!("package-wrong-folder-renderer"),
        Some((Kind::Plugin, Wrong::Place)) => rox_i18n::t!("package-wrong-place-plugin"),
        Some((Kind::Renderer, Wrong::Place)) => rox_i18n::t!("package-wrong-place-renderer"),
        None => SharedString::from(why.to_string()),
    }
}

fn install_package(path: PathBuf, origin: AnyWindowHandle, cx: &mut App) {
    cx.spawn(async move |cx| {
        let archive = path.clone();
        let installed = cx
            .background_executor()
            .spawn(async move {
                let peek = package::peek(&archive)?;
                host::install_file(&archive)?;

                let kind = peek.manifest.kind();
                Ok::<_, String>((peek.manifest.name, kind))
            })
            .await;

        cx.update(|cx| {
            let toast = match installed {
                Ok((name, kind)) => {
                    host::rescan(cx);
                    origin
                        .update(cx, |_, window, cx| {
                            rox_panel_api::panel_settings::open_app_page(
                                installed_page(kind),
                                window,
                                cx,
                            );
                        })
                        .ok();

                    Toast::new(
                        panel::Tone::Good,
                        rox_i18n::t!("settings-plugins-installed", name = name),
                    )
                }
                Err(e) => {
                    log::warn!("documents: installing {}: {e}", path.display());
                    Toast::new(panel::Tone::Bad, package_reason(&e)).title(rox_i18n::t!(
                        "settings-plugins-install-failed",
                        file = file_name(&path)
                    ))
                }
            };
            toast.post(origin, cx);
        })
        .ok();
    })
    .detach();
}

fn file_name(path: &Path) -> String {
    path.file_name()
        .map(|name| name.to_string_lossy().into_owned())
        .unwrap_or_else(|| path.display().to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_renderer_lands_on_the_page_that_lists_it() {
        assert_eq!(installed_page(Kind::Renderer), "settings-page-renderers");
        assert_eq!(installed_page(Kind::Plugin), "settings-page-plugins");
    }

    #[test]
    fn a_package_under_the_other_kinds_names_is_told_in_words() {
        rox_i18n::set_locale(Some(rox_i18n::SOURCE_LOCALE));

        for kind in Kind::ALL {
            for wrong in [Wrong::File, Wrong::Folder, Wrong::Place] {
                assert_eq!(
                    package_reason(&kind.wrong(wrong)).as_ref(),
                    kind.wrong(wrong)
                );
            }
        }
        assert_eq!(
            package_reason("the package holds no plugin.json").as_ref(),
            "the package holds no plugin.json"
        );
    }
}
