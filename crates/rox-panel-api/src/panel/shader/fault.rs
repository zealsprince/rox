//! The one place that decides what a shader error is headed with, so Settings and the panels say
//! the same thing.

use std::path::PathBuf;

use gpui::{Div, SharedString};

use super::{image_fault, no_pipeline_note, no_pipeline_title, unsupported};
use crate::panel::{Tone, banner};

/// Why a shader isn't drawing, or what stopped a file action on it.
#[derive(Clone, Debug, PartialEq)]
pub enum ShaderError {
    /// The approval gate held the source back, so it never got as far as compiling.
    Unapproved,

    Unread {
        path: PathBuf,
        error: String,
    },

    Eject(String),

    /// Registration turned the program down, for its code, one of its images or the renderer.
    Program(String),
}

impl std::fmt::Display for ShaderError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Unapproved => f.write_str(
                "this shader arrived with a workspace and hasn't been approved on this machine",
            ),

            Self::Unread { path, error } => write!(f, "reading {}: {error}", path.display()),

            Self::Eject(error) => write!(f, "ejecting: {error}"),

            Self::Program(error) => f.write_str(error),
        }
    }
}

/// A shader error as its banner shows it.
pub struct ShaderFault {
    pub tone: Tone,
    pub title: SharedString,
    pub lines: Vec<SharedString>,
    pub keywords: &'static [&'static str],
}

impl ShaderFault {
    /// The first `max` lines of the detail, for a surface with less room than Settings.
    pub fn clipped(mut self, max: usize) -> Self {
        self.lines = self
            .lines
            .iter()
            .flat_map(|text| text.lines())
            .take(max)
            .map(|line| SharedString::from(line.to_string()))
            .collect();
        self
    }

    pub fn banner(&self) -> Div {
        banner(self.tone, self.title.clone(), self.lines.clone())
    }
}

impl From<ShaderError> for ShaderFault {
    fn from(error: ShaderError) -> Self {
        let bad = |title, line, keywords| ShaderFault {
            tone: Tone::Bad,
            title,
            lines: vec![line],
            keywords,
        };

        match error {
            ShaderError::Unapproved => ShaderFault {
                tone: Tone::Warn,
                title: rox_i18n::t!("settings-shader-unapproved-title"),
                lines: vec![
                    rox_i18n::t!("shader-unapproved-post"),
                    rox_i18n::t!("settings-shader-unapproved-note"),
                ],
                keywords: &["shader", "approve", "approval", "pending"],
            },

            ShaderError::Unread { path, error } => bad(
                rox_i18n::t!("settings-shader-unread-title"),
                rox_i18n::t!(
                    "shader-read-error",
                    path = path.display().to_string(),
                    error = error
                ),
                &["shader", "error", "file", "read"],
            ),

            ShaderError::Eject(error) => bad(
                rox_i18n::t!("settings-shader-eject-error-title"),
                rox_i18n::t!("shader-eject-failed", error = error),
                &["shader", "error", "file", "write", "eject"],
            ),

            ShaderError::Program(error) if unsupported(&error) => bad(
                no_pipeline_title(),
                no_pipeline_note(),
                &["shader", "error", "compile"],
            ),

            ShaderError::Program(error) if image_fault(&error) => bad(
                rox_i18n::t!("settings-shader-image-error-title"),
                error.into(),
                &["shader", "error", "image", "asset"],
            ),

            ShaderError::Program(error) => bad(
                rox_i18n::t!("settings-shader-compile-error-title"),
                error.into(),
                &["shader", "error", "compile"],
            ),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn title(error: ShaderError) -> SharedString {
        ShaderFault::from(error).title
    }

    #[test]
    fn each_kind_of_shader_fault_has_its_own_headline() {
        let faults = [
            ShaderError::Unapproved,
            ShaderError::Unread {
                path: "/gone.wgsl".into(),
                error: "no such file".to_string(),
            },
            ShaderError::Eject("not a directory".to_string()),
            ShaderError::Program("unsupported".to_string()),
            ShaderError::Program("asset 'plate': not found".to_string()),
            ShaderError::Program("main: unknown identifier".to_string()),
        ];

        let titles: std::collections::HashSet<_> = faults.into_iter().map(title).collect();
        assert_eq!(titles.len(), 6);
        assert_eq!(
            title(ShaderError::Program("main: oops".to_string())),
            rox_i18n::t!("settings-shader-compile-error-title")
        );
    }

    #[test]
    fn a_clipped_fault_keeps_its_headline_and_its_first_lines() {
        let fault = ShaderFault::from(ShaderError::Program("one\ntwo\nthree".to_string()));
        let title = fault.title.clone();

        let clipped = fault.clipped(2);
        assert_eq!(clipped.title, title);
        assert_eq!(clipped.lines, ["one", "two"]);
    }
}
