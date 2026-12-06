//! A document from outside is untrusted: opening one lists it and asks, and nothing runs.

use std::path::{Path, PathBuf};
use std::sync::{Mutex, OnceLock, PoisonError};

use gpui::{AnyWindowHandle, App, Context, SharedString, Window};
use rox_library::open_files::Document;
use rox_panel_api::panel;
use rox_panel_api::toast::Toast;
use rox_plugins::kind::{self, Kind, Wrong};
use rox_plugins::load_error::{Holder, LoadError, Part};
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
        Some((kind, wrong)) => wrong_kind_line(kind, wrong),
        None => SharedString::from(why.to_string()),
    }
}

fn wrong_kind_line(kind: Kind, wrong: Wrong) -> SharedString {
    match (kind, wrong) {
        (Kind::Plugin, Wrong::File) => rox_i18n::t!("package-wrong-file-plugin"),
        (Kind::Renderer, Wrong::File) => rox_i18n::t!("package-wrong-file-renderer"),
        (Kind::Plugin, Wrong::Folder) => rox_i18n::t!("package-wrong-folder-plugin"),
        (Kind::Renderer, Wrong::Folder) => rox_i18n::t!("package-wrong-folder-renderer"),
        (Kind::Plugin, Wrong::Place) => rox_i18n::t!("package-wrong-place-plugin"),
        (Kind::Renderer, Wrong::Place) => rox_i18n::t!("package-wrong-place-renderer"),
    }
}

/// Why a plugin, renderer or package won't load, in the reader's language. Names, paths and the
/// libraries' own text pass through untranslated.
pub(crate) fn load_error_line(error: &LoadError) -> SharedString {
    let noun = |kind: &Kind| match kind {
        Kind::Plugin => "plugin",
        Kind::Renderer => "renderer",
    };

    match error {
        LoadError::Unreadable { file, reason } => rox_i18n::t!(
            "plugin-error-unreadable",
            file = file.clone(),
            reason = reason.clone()
        ),
        LoadError::NotPlainFile { file } => {
            rox_i18n::t!("plugin-error-not-plain", file = file.clone())
        }
        LoadError::TooLarge { file, max } => rox_i18n::t!(
            "plugin-error-too-large",
            file = file.clone(),
            max = max.to_string()
        ),
        LoadError::Json { file, detail } => rox_i18n::t!(
            "plugin-error-json",
            file = file.clone(),
            detail = detail.clone()
        ),
        LoadError::NotUtf8 { file } => rox_i18n::t!("plugin-error-not-utf8", file = file.clone()),
        LoadError::BadId { file, id, kind } => rox_i18n::t!(
            "plugin-error-bad-id",
            file = file.clone(),
            id = id.clone(),
            kind = noun(kind)
        ),
        LoadError::Api {
            file,
            api,
            min,
            max,
        } => rox_i18n::t!(
            "plugin-error-api",
            file = file.clone(),
            api = api.to_string(),
            min = min.to_string(),
            max = max.to_string()
        ),
        LoadError::Rule { detail } => rox_i18n::t!("plugin-error-rule", detail = detail.clone()),
        LoadError::WrongKind { kind, wrong } => wrong_kind_line(*kind, *wrong),
        LoadError::NoInterpreter { interpreter } => rox_i18n::t!(
            "plugin-error-no-interpreter",
            interpreter = interpreter.clone()
        ),
        LoadError::NoBuild { platform } => {
            rox_i18n::t!("plugin-error-no-build", platform = platform.clone())
        }
        LoadError::Leaves { part, path } => {
            let key = match part {
                Part::Entry => "plugin-error-entry-leaves",
                Part::Icon => "plugin-error-icon-leaves",
            };
            rox_i18n::t!(key, path = path.clone())
        }
        LoadError::Missing { part, path } => {
            let key = match part {
                Part::Entry => "plugin-error-entry-missing",
                Part::Icon => "plugin-error-icon-missing",
            };
            rox_i18n::t!(key, path = path.clone())
        }
        LoadError::IconNotSvg { path } => {
            rox_i18n::t!("plugin-error-icon-not-svg", path = path.clone())
        }
        LoadError::IconTooLarge { path, kib } => rox_i18n::t!(
            "plugin-error-icon-too-large",
            path = path.clone(),
            kib = kib.to_string()
        ),
        LoadError::IconUnreadable { path, reason } => rox_i18n::t!(
            "plugin-error-icon-unreadable",
            path = path.clone(),
            reason = reason.clone()
        ),
        LoadError::IconEmbedsImage { path } => {
            rox_i18n::t!("plugin-error-icon-embeds-image", path = path.clone())
        }
        LoadError::ActionIcon { action, error } => rox_i18n::t!(
            "plugin-error-action-icon",
            action = action.clone(),
            reason = load_error_line(error).to_string()
        ),
        LoadError::PackageSymlink => rox_i18n::t!("plugin-error-package-symlink"),
        LoadError::FolderSymlink => rox_i18n::t!("plugin-error-folder-symlink"),
        LoadError::Held { holder, kind, id } => {
            let (key, holder) = match holder {
                Holder::Folder(path) => ("plugin-error-held-folder", path),
                Holder::Package(file) => ("plugin-error-held-package", file),
            };
            rox_i18n::t!(
                key,
                holder = holder.clone(),
                kind = noun(kind),
                id = id.clone()
            )
        }
        LoadError::FolderNamed { folder, kind, id } => rox_i18n::t!(
            "plugin-error-folder-named",
            folder = folder.clone(),
            kind = noun(kind),
            id = id.clone()
        ),
        LoadError::Reserved { name } => rox_i18n::t!("plugin-error-reserved", name = name.clone()),
        LoadError::Hash { detail } => rox_i18n::t!("plugin-error-hash", detail = detail.clone()),
        LoadError::NotAPackage => rox_i18n::t!("plugin-error-not-a-package"),
        LoadError::NoManifest { file } => {
            rox_i18n::t!("plugin-error-no-manifest", file = file.clone())
        }
        LoadError::NotAtTop { file, folder } => rox_i18n::t!(
            "plugin-error-not-at-top",
            file = file.clone(),
            folder = folder.clone()
        ),
        LoadError::Archive { detail } if detail == rox_package::NOT_A_PACKAGE => {
            rox_i18n::t!("plugin-error-not-readable")
        }
        LoadError::Archive { detail } => {
            rox_i18n::t!("plugin-error-archive", detail = detail.clone())
        }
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
                Ok::<_, LoadError>((peek.manifest.name, kind))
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
                    Toast::new(panel::Tone::Bad, load_error_line(&e)).title(rox_i18n::t!(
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

pub(crate) fn file_name(path: &Path) -> String {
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

    /// One of each variant, with the argument the line has to carry through untranslated.
    fn every_load_error() -> Vec<(LoadError, &'static str)> {
        let s = |text: &str| text.to_string();
        let leaf = || LoadError::IconNotSvg {
            path: s("love.png"),
        };

        vec![
            (
                LoadError::Unreadable {
                    file: s("plugin.json"),
                    reason: s("denied"),
                },
                "denied",
            ),
            (
                LoadError::NotPlainFile {
                    file: s("plugin.json"),
                },
                "plugin.json",
            ),
            (
                LoadError::TooLarge {
                    file: s("plugin.json"),
                    max: 262144,
                },
                "262144",
            ),
            (
                LoadError::Json {
                    file: s("plugin.json"),
                    detail: s("EOF at line 3"),
                },
                "line 3",
            ),
            (
                LoadError::NotUtf8 {
                    file: s("renderer.json"),
                },
                "renderer.json",
            ),
            (
                LoadError::BadId {
                    file: s("plugin.json"),
                    id: s("Bad Id"),
                    kind: Kind::Plugin,
                },
                "Bad Id",
            ),
            (
                LoadError::Api {
                    file: s("plugin.json"),
                    api: 7,
                    min: 1,
                    max: 1,
                },
                "7",
            ),
            (
                LoadError::Rule {
                    detail: s("plugin: action \"x\" has no label"),
                },
                "no label",
            ),
            (
                LoadError::WrongKind {
                    kind: Kind::Renderer,
                    wrong: Wrong::File,
                },
                ".roxr",
            ),
            (
                LoadError::NoInterpreter {
                    interpreter: s("python3"),
                },
                "python3",
            ),
            (
                LoadError::NoBuild {
                    platform: s("linux-riscv64"),
                },
                "linux-riscv64",
            ),
            (
                LoadError::Leaves {
                    part: Part::Entry,
                    path: s("../run"),
                },
                "../run",
            ),
            (
                LoadError::Leaves {
                    part: Part::Icon,
                    path: s("/etc/i.svg"),
                },
                "/etc/i.svg",
            ),
            (
                LoadError::Missing {
                    part: Part::Entry,
                    path: s("tones.py"),
                },
                "tones.py",
            ),
            (
                LoadError::Missing {
                    part: Part::Icon,
                    path: s("icon.svg"),
                },
                "icon.svg",
            ),
            (leaf(), "love.png"),
            (
                LoadError::IconTooLarge {
                    path: s("big.svg"),
                    kib: 64,
                },
                "64",
            ),
            (
                LoadError::IconUnreadable {
                    path: s("i.svg"),
                    reason: s("denied"),
                },
                "denied",
            ),
            (
                LoadError::IconEmbedsImage {
                    path: s("photo.svg"),
                },
                "photo.svg",
            ),
            (
                LoadError::ActionIcon {
                    action: s("love"),
                    error: Box::new(leaf()),
                },
                "love.png",
            ),
            (LoadError::PackageSymlink, ""),
            (LoadError::FolderSymlink, ""),
            (
                LoadError::Held {
                    holder: Holder::Folder(s("plugins/tones")),
                    kind: Kind::Plugin,
                    id: s("tones"),
                },
                "plugins/tones",
            ),
            (
                LoadError::Held {
                    holder: Holder::Package(s("old.roxp")),
                    kind: Kind::Renderer,
                    id: s("bars"),
                },
                "old.roxp",
            ),
            (
                LoadError::FolderNamed {
                    folder: s("tone"),
                    kind: Kind::Plugin,
                    id: s("tones"),
                },
                "tone",
            ),
            (
                LoadError::Reserved {
                    name: s(".signatures"),
                },
                ".signatures",
            ),
            (
                LoadError::Hash {
                    detail: s("a.txt: denied"),
                },
                "a.txt: denied",
            ),
            (LoadError::NotAPackage, ".roxp"),
            (
                LoadError::NoManifest {
                    file: s("plugin.json"),
                },
                "plugin.json",
            ),
            (
                LoadError::NotAtTop {
                    file: s("plugin.json"),
                    folder: s("tones"),
                },
                "tones/",
            ),
            (
                LoadError::Archive {
                    detail: s(rox_package::NOT_A_PACKAGE),
                },
                "rox",
            ),
            (
                LoadError::Archive {
                    detail: s("bad zip header"),
                },
                "bad zip header",
            ),
        ]
    }

    #[test]
    fn every_load_error_reads_in_words_with_its_argument() {
        rox_i18n::set_locale(Some(rox_i18n::SOURCE_LOCALE));

        for (error, argument) in every_load_error() {
            let line = load_error_line(&error);

            assert!(!line.contains('⟦'), "{error:?}: {line}");
            assert!(
                line.contains(argument),
                "{error:?}: {line} lacks {argument:?}"
            );
        }
    }

    #[test]
    fn a_load_error_names_its_kind() {
        rox_i18n::set_locale(Some(rox_i18n::SOURCE_LOCALE));

        let held = |kind| LoadError::Held {
            holder: Holder::Package("old.roxp".into()),
            kind,
            id: "bars".into(),
        };

        assert!(load_error_line(&held(Kind::Renderer)).contains("renderer bars"));
        assert!(load_error_line(&held(Kind::Plugin)).contains("plugin bars"));
    }
}
