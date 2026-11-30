//! rox's own documents arriving from outside: workspaces, plugins,
//! renderers, objects and `rox://` links, from a launch, a second launch, a
//! macOS open event or a drop on a window. A document from outside is
//! untrusted, so opening one lists it and asks: nothing runs, applies or
//! switches on by itself.
//!
//! A workspace goes through the same import and apply confirm the menu
//! shows, a plugin or a renderer through the same install its settings page
//! runs.
//! Objects and links go to handlers the canvas and the catalog set.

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

/// What arrived before any workspace window was up to take it.
static PENDING: Mutex<Vec<Document>> = Mutex::new(Vec::new());

static OBJECT_HANDLER: OnceLock<fn(PathBuf, &mut App)> = OnceLock::new();
static LINK_HANDLER: OnceLock<fn(&str, &mut App)> = OnceLock::new();

/// A workspace is imported and offered through the apply confirm. A plugin
/// or a renderer is installed and the page that lists it opens. An object goes to the
/// object handler, a link to the link handler. Queues until a workspace
/// window exists.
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

/// Open what queued while no workspace window was up. Called as one opens.
pub(crate) fn drain(cx: &mut App) {
    let pending = std::mem::take(&mut *PENDING.lock().unwrap_or_else(PoisonError::into_inner));
    open(pending, cx);
}

/// [`open`] against one workspace, for a drop on its window.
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

            // Deferred: a handler reaches into the canvas, which may sit in
            // this workspace, and this runs inside its update.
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

/// Set once objects install. Until then an object is logged and dropped.
pub(crate) fn set_object_handler(handler: fn(PathBuf, &mut App)) {
    let _ = OBJECT_HANDLER.set(handler);
}

/// Set once the catalog reads links. Until then a link is logged and
/// dropped.
pub(crate) fn set_link_handler(handler: fn(&str, &mut App)) {
    let _ = LINK_HANDLER.set(handler);
}

/// The object handler: installed, then placed in the canvas that last had
/// focus in the front workspace, through the place confirm when its card has
/// something to review. With no canvas in the layout it stays installed, and
/// a toast says it needs one.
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
            // Outside this workspace update: a place with nothing to review
            // edits the canvas at once, and that reaches back into the
            // workspace, which gpui refuses while it's mid-update.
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

/// The settings page a package just installed lists on. A renderer has a
/// page of its own and never shows on the Plugins page.
pub(crate) fn installed_page(kind: Kind) -> &'static str {
    match kind {
        Kind::Renderer => crate::panels::canvas::RENDERERS_PAGE,
        Kind::Plugin => "settings-page-plugins",
    }
}

/// Why a package was refused, in the reader's language when it's one of the
/// lines saying a package is under the other kind's names. Anything else is
/// the package layer's own English.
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

/// Install off the UI thread, the way the settings pages do: the hash and
/// the copy both scale with the archive. The page that lists it opens on
/// success so the new row is in view. Switching it on stays the user's call.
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
