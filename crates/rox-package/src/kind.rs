use std::path::Path;

use serde::{Deserialize, Serialize};

#[derive(
    Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize,
)]
#[serde(rename_all = "lowercase")]
pub enum Kind {
    #[default]
    Plugin,
    Renderer,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Wrong {
    File,
    Folder,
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

    /// `<kind>/<id>`, the one string that names a package: ids are unique only within a kind.
    pub fn name(self, id: &str) -> String {
        format!("{}/{id}", self.noun())
    }

    pub const fn other(self) -> Kind {
        match self {
            Kind::Plugin => Kind::Renderer,
            Kind::Renderer => Kind::Plugin,
        }
    }

    pub fn of_ext(ext: &str) -> Option<Kind> {
        Kind::ALL
            .into_iter()
            .find(|kind| ext.eq_ignore_ascii_case(kind.ext()))
    }

    pub fn of_path(path: &Path) -> Option<Kind> {
        Kind::of_ext(path.extension()?.to_str()?)
    }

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

/// A `<kind>/<id>` that names a plugin or a renderer. The id comes back unchecked.
pub fn parse_name(name: &str) -> Option<(Kind, &str)> {
    let (noun, id) = name.split_once('/')?;
    let kind = Kind::ALL.into_iter().find(|kind| kind.noun() == noun)?;

    (!id.is_empty() && !id.contains('/')).then_some((kind, id))
}

pub fn refused(why: &str) -> Option<(Kind, Wrong)> {
    Kind::ALL.into_iter().find_map(|kind| {
        [Wrong::File, Wrong::Folder, Wrong::Place]
            .into_iter()
            .find(|wrong| kind.wrong(*wrong) == why)
            .map(|wrong| (kind, wrong))
    })
}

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
    fn a_package_is_named_by_kind_and_id() {
        assert_eq!(
            Kind::Renderer.name("zealsprince-aero"),
            "renderer/zealsprince-aero"
        );
        assert_eq!(parse_name("plugin/tones"), Some((Kind::Plugin, "tones")));
        assert_eq!(parse_name("renderer/aero"), Some((Kind::Renderer, "aero")));

        for bad in [
            "tones",
            "workspace/aero",
            "plugin/",
            "/tones",
            "plugin/a/b",
            "Plugin/tones",
        ] {
            assert_eq!(parse_name(bad), None, "{bad}");
        }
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
