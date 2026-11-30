//! The two kinds of package that carry a program, a plugin and a renderer,
//! and the names an author and a user meet for each: the file's extension,
//! the manifest's file name and the folder under the data dir. Every other
//! crate asks here, so no call site spells one out.
//!
//! Underneath, both are one format (ADR 32, ADR 37): one archive reader, one
//! hash, one approval. Only these names differ, and a package under the other
//! kind's names is refused with a line saying where it belongs.

use std::path::Path;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Kind {
    Plugin,
    Renderer,
}

/// What a package under the wrong names got wrong, which picks the line
/// that says how to fix it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Wrong {
    /// A file under the other kind's extension, or holding the other kind's
    /// manifest.
    File,
    /// A folder in the other kind's data folder, or holding the other kind's
    /// manifest.
    Folder,
    /// A file that's right in itself, in the other kind's data folder.
    Place,
}

impl Kind {
    pub const ALL: [Kind; 2] = [Kind::Plugin, Kind::Renderer];

    pub const fn ext(self) -> &'static str {
        match self {
            Kind::Plugin => "roxp",
            Kind::Renderer => "roxr",
        }
    }

    pub const fn manifest(self) -> &'static str {
        match self {
            Kind::Plugin => "plugin.json",
            Kind::Renderer => "renderer.json",
        }
    }

    /// Its folder under the data dir.
    pub const fn folder(self) -> &'static str {
        match self {
            Kind::Plugin => "plugins",
            Kind::Renderer => "renderers",
        }
    }

    pub const fn noun(self) -> &'static str {
        match self {
            Kind::Plugin => "plugin",
            Kind::Renderer => "renderer",
        }
    }

    pub const fn other(self) -> Kind {
        match self {
            Kind::Plugin => Kind::Renderer,
            Kind::Renderer => Kind::Plugin,
        }
    }

    /// Case folded, as every file type rox opens is.
    pub fn of_ext(ext: &str) -> Option<Kind> {
        Kind::ALL
            .into_iter()
            .find(|kind| ext.eq_ignore_ascii_case(kind.ext()))
    }

    pub fn of_path(path: &Path) -> Option<Kind> {
        Kind::of_ext(path.extension()?.to_str()?)
    }

    /// The refusal for a package of this kind under the wrong names. A person
    /// reads it under the file's name, so it names no path. The app words it
    /// in their language through [`refused`]; the log and the socket keep
    /// this English.
    pub fn wrong(self, wrong: Wrong) -> String {
        let (noun, ext, manifest, folder) =
            (self.noun(), self.ext(), self.manifest(), self.folder());

        match wrong {
            Wrong::File => format!(
                "This is a {noun}. A {noun} ships as a .{ext} file with a {manifest} manifest."
            ),
            Wrong::Folder => format!(
                "This is a {noun}. Its folder goes in the {folder} folder and holds a {manifest} manifest."
            ),
            Wrong::Place => {
                format!("This is a {noun}. Its .{ext} file goes in the {folder} folder.")
            }
        }
    }
}

/// Which kind and which mistake a refusal names, when it's one of
/// [`Kind::wrong`]'s lines.
pub fn refused(why: &str) -> Option<(Kind, Wrong)> {
    Kind::ALL.into_iter().find_map(|kind| {
        [Wrong::File, Wrong::Folder, Wrong::Place]
            .into_iter()
            .find(|wrong| kind.wrong(*wrong) == why)
            .map(|wrong| (kind, wrong))
    })
}

/// The kind a manifest declares, by whether it carries the renderer
/// capability, read before the manifest is checked so a mismatch is the
/// first thing said. None when the text isn't JSON.
pub fn declared(text: &str) -> Option<Kind> {
    let document: serde_json::Value = serde_json::from_str(text).ok()?;

    Some(match document["capabilities"]["renderer"].is_null() {
        true => Kind::Plugin,
        false => Kind::Renderer,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn each_kind_has_its_own_names() {
        assert_eq!(
            Kind::ALL.map(|kind| (kind.ext(), kind.manifest(), kind.folder())),
            [
                ("roxp", "plugin.json", "plugins"),
                ("roxr", "renderer.json", "renderers"),
            ]
        );
    }

    #[test]
    fn an_extension_names_its_kind_in_any_case() {
        assert_eq!(
            Kind::of_path(Path::new("a/bars.roxr")),
            Some(Kind::Renderer)
        );
        assert_eq!(Kind::of_path(Path::new("TONES.ROXP")), Some(Kind::Plugin));
        assert_eq!(Kind::of_path(Path::new("look.roxw")), None);
        assert_eq!(Kind::of_path(Path::new("roxr")), None);
    }

    #[test]
    fn every_refusal_reads_back_as_itself() {
        assert_eq!(
            Kind::Renderer.wrong(Wrong::File),
            "This is a renderer. A renderer ships as a .roxr file with a renderer.json manifest."
        );

        for kind in Kind::ALL {
            for wrong in [Wrong::File, Wrong::Folder, Wrong::Place] {
                assert_eq!(refused(&kind.wrong(wrong)), Some((kind, wrong)));
            }
        }
        assert_eq!(refused("the package holds no plugin.json"), None);
    }

    #[test]
    fn the_renderer_capability_declares_a_renderer() {
        let renderer = r#"{ "capabilities": { "renderer": { "label": "Bars" } } }"#;
        assert_eq!(declared(renderer), Some(Kind::Renderer));
        assert_eq!(
            declared(r#"{ "capabilities": { "source": {} } }"#),
            Some(Kind::Plugin)
        );
        assert_eq!(declared("{}"), Some(Kind::Plugin));
        assert_eq!(declared("not json"), None);
    }
}
