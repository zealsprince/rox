//! Why a plugin or renderer folder, or a package, doesn't load. `Display` is the English line the
//! log and `rox --check` print. The settings window words each variant itself, so this crate
//! stays free of the translation stack.

use std::fmt;

use rox_package::kind::{self, Kind, Wrong};

#[derive(Clone, Debug, PartialEq)]
pub enum Part {
    Entry,
    Icon,
}

impl Part {
    fn word(&self) -> &'static str {
        match self {
            Part::Entry => "entry",
            Part::Icon => "icon",
        }
    }
}

#[derive(Clone, Debug, PartialEq)]
pub enum Holder {
    /// `<kind folder>/<id>`.
    Folder(String),
    /// The package's file name.
    Package(String),
}

#[derive(Clone, Debug, PartialEq)]
pub enum LoadError {
    /// A manifest that can't be opened or read, with the OS reason.
    Unreadable {
        file: String,
        reason: String,
    },
    NotPlainFile {
        file: String,
    },
    TooLarge {
        file: String,
        max: u64,
    },
    /// The JSON library's own text.
    Json {
        file: String,
        detail: String,
    },
    NotUtf8 {
        file: String,
    },
    BadId {
        file: String,
        id: String,
        kind: Kind,
    },
    Api {
        file: String,
        api: u32,
        min: u32,
        max: u32,
    },
    /// A manifest rule broken. The detail is the rule in English, as the manifest docs word it.
    Rule {
        detail: String,
    },
    WrongKind {
        kind: Kind,
        wrong: Wrong,
    },
    NoInterpreter {
        interpreter: String,
    },
    NoBuild {
        platform: String,
    },
    Leaves {
        part: Part,
        path: String,
    },
    Missing {
        part: Part,
        path: String,
    },
    IconNotSvg {
        path: String,
    },
    IconTooLarge {
        path: String,
        kib: u64,
    },
    IconUnreadable {
        path: String,
        reason: String,
    },
    IconEmbedsImage {
        path: String,
    },
    ActionIcon {
        action: String,
        error: Box<LoadError>,
    },
    PackageSymlink,
    FolderSymlink,
    Held {
        holder: Holder,
        kind: Kind,
        id: String,
    },
    FolderNamed {
        folder: String,
        kind: Kind,
        id: String,
    },
    Reserved {
        name: String,
    },
    /// Reading the folder to hash it failed.
    Hash {
        detail: String,
    },
    NotAPackage,
    NoManifest {
        file: String,
    },
    NotAtTop {
        file: String,
        folder: String,
    },
    /// The archive itself, or copying it out of the cache.
    Archive {
        detail: String,
    },
}

impl LoadError {
    /// The other kind's wording comes back as its variant, so a caller can still tell which kind
    /// the package really is.
    pub fn archive(detail: String) -> LoadError {
        match kind::refused(&detail) {
            Some((kind, wrong)) => LoadError::WrongKind { kind, wrong },
            None => LoadError::Archive { detail },
        }
    }

    /// The kind a misplaced package says it is, which outranks the folder it sits in.
    pub fn named_kind(&self) -> Option<Kind> {
        match self {
            LoadError::WrongKind { kind, .. } => Some(*kind),
            _ => None,
        }
    }
}

impl fmt::Display for LoadError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            LoadError::Unreadable { file, reason } => write!(f, "{file}: {reason}"),
            LoadError::NotPlainFile { file } => write!(f, "{file} is not a plain file"),
            LoadError::TooLarge { file, max } => write!(f, "{file} is larger than {max} bytes"),
            LoadError::Json { file, detail } => write!(f, "{file}: {detail}"),
            LoadError::NotUtf8 { file } => write!(f, "{file} isn't UTF-8"),
            LoadError::BadId { file, id, kind } => {
                write!(f, "{file}: id {id:?} is not a valid {} id", kind.noun())
            }
            LoadError::Api {
                file,
                api,
                min,
                max,
            } => write!(
                f,
                "{file}: api {api} is outside what this rox supports ({min}..={max})"
            ),
            LoadError::Rule { detail } => f.write_str(detail),
            LoadError::WrongKind { kind, wrong } => f.write_str(&kind.wrong(*wrong)),
            LoadError::NoInterpreter { interpreter } => {
                write!(f, "interpreter {interpreter} not found")
            }
            LoadError::NoBuild { platform } => write!(f, "no build for {platform}"),
            LoadError::Leaves { part, path } => {
                write!(f, "{} path {path:?} leaves the plugin folder", part.word())
            }
            LoadError::Missing { part, path } => write!(f, "{} {path} is missing", part.word()),
            LoadError::IconNotSvg { path } => write!(f, "icon {path} isn't an .svg file"),
            LoadError::IconTooLarge { path, kib } => write!(f, "icon {path} is over {kib} KiB"),
            LoadError::IconUnreadable { path, reason } => write!(f, "icon {path}: {reason}"),
            LoadError::IconEmbedsImage { path } => {
                write!(f, "icon {path} embeds an image, which an icon can't")
            }
            LoadError::ActionIcon { action, error } => write!(f, "action {action:?}: {error}"),
            LoadError::PackageSymlink => f.write_str("the package is a symlink"),
            LoadError::FolderSymlink => f.write_str("the folder is a symlink"),
            LoadError::Held { holder, kind, id } => {
                match holder {
                    Holder::Folder(path) => write!(f, "the folder {path}")?,
                    Holder::Package(file) => f.write_str(file)?,
                }
                write!(f, " already holds {} {id}", kind.noun())
            }
            LoadError::FolderNamed { folder, kind, id } => write!(
                f,
                "the folder is named {folder} but holds {} {id}",
                kind.noun()
            ),
            LoadError::Reserved { name } => {
                write!(f, "the folder holds {name}/, a name kept for signatures")
            }
            LoadError::Hash { detail } => f.write_str(detail),
            LoadError::NotAPackage => {
                let names: Vec<String> = Kind::ALL
                    .iter()
                    .map(|kind| format!(".{}", kind.ext()))
                    .collect();
                write!(f, "it isn't a {} file", names.join(" or "))
            }
            LoadError::NoManifest { file } => write!(f, "the package holds no {file}"),
            LoadError::NotAtTop { file, folder } => write!(
                f,
                "{file} has to sit at the top of the package, not inside {folder}/"
            ),
            LoadError::Archive { detail } => f.write_str(detail),
        }
    }
}

/// So a caller that still speaks `String` keeps the English line it always had.
impl From<LoadError> for String {
    fn from(error: LoadError) -> String {
        error.to_string()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_other_kinds_wording_comes_back_as_its_variant() {
        let wrong = Kind::Renderer.wrong(Wrong::File);

        assert_eq!(
            LoadError::archive(wrong.clone()),
            LoadError::WrongKind {
                kind: Kind::Renderer,
                wrong: Wrong::File
            }
        );
        assert_eq!(LoadError::archive(wrong).named_kind(), Some(Kind::Renderer));
        assert_eq!(
            LoadError::archive("zip: bad header".into()),
            LoadError::Archive {
                detail: "zip: bad header".into()
            }
        );
    }

    #[test]
    fn the_english_lines_read_as_they_did() {
        let held = LoadError::Held {
            holder: Holder::Folder("plugins/tones".into()),
            kind: Kind::Plugin,
            id: "tones".into(),
        };
        assert_eq!(
            held.to_string(),
            "the folder plugins/tones already holds plugin tones"
        );

        let icon = LoadError::ActionIcon {
            action: "love".into(),
            error: Box::new(LoadError::IconNotSvg {
                path: "love.png".into(),
            }),
        };
        assert_eq!(
            icon.to_string(),
            "action \"love\": icon love.png isn't an .svg file"
        );
        assert_eq!(
            LoadError::NotAPackage.to_string(),
            "it isn't a .roxp or .roxr file"
        );
    }
}
