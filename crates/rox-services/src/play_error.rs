//! What stopped the player or cost it a track, as one line and, for a stream its source refused,
//! in parts.

use gpui::SharedString;
use rox_library::cue::{self, Origin};
use rox_playback::failure::Refused;

use crate::plugins::NoticeLink;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PlayError {
    pub line: SharedString,
    pub refusal: Option<Refusal>,
}

/// A plugin's or a server's answer to a track it wouldn't play.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Refusal {
    pub source: String,
    /// The name the source goes by.
    pub name: SharedString,
    pub message: SharedString,
    pub link: Option<NoticeLink>,
}

impl PlayError {
    pub fn refused(source: Option<&str>, refused: Refused) -> PlayError {
        let named =
            source.filter(|source| matches!(Origin::of(source), Origin::Plugin | Origin::Subsonic));

        let Some(source) = named else {
            return rox_i18n::t!("player-stream-refused", reason = refused.message).into();
        };

        let name = cue::source_label(source);
        PlayError {
            line: rox_i18n::t!(
                "player-stream-refused-by",
                source = name.clone(),
                reason = refused.message.clone()
            ),
            refusal: Some(Refusal {
                source: source.to_string(),
                name: name.into(),
                message: refused.message.into(),
                link: refused.link.map(|link| NoticeLink {
                    url: link.url,
                    label: link.label,
                }),
            }),
        }
    }
}

impl Refusal {
    /// The message, led by the source's name unless it says the name itself.
    pub fn short(&self) -> SharedString {
        let names_it = self
            .message
            .to_lowercase()
            .contains(&self.name.to_lowercase());
        if names_it {
            return self.message.clone();
        }

        rox_i18n::t!(
            "player-refusal-short",
            source = self.name.to_string(),
            reason = self.message.to_string()
        )
    }
}

impl From<SharedString> for PlayError {
    fn from(line: SharedString) -> PlayError {
        PlayError {
            line,
            refusal: None,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use rox_playback::failure::Link;

    fn sign_in() -> Refused {
        Refused {
            message: "Sign in first".into(),
            link: Some(Link {
                url: "https://example.com/device".into(),
                label: "Sign In".into(),
            }),
        }
    }

    #[test]
    fn a_plugins_refusal_keeps_its_parts() {
        let error = PlayError::refused(Some("plugin:demo"), sign_in());
        let refusal = error.refusal.expect("a plugin's refusal has parts");

        assert_eq!(refusal.source, "plugin:demo");
        assert_eq!(refusal.message, "Sign in first");
        assert_eq!(refusal.link.unwrap().label, "Sign In");
        assert!(error.line.contains("Sign in first"), "{}", error.line);

        let server = PlayError::refused(Some("subsonic:9f2a1c"), "server returned 500".into());
        assert_eq!(server.refusal.unwrap().link, None);
    }

    #[test]
    fn a_station_and_a_local_file_keep_the_one_line() {
        for source in [Some("radio"), Some("local"), None] {
            let error = PlayError::refused(source, "server returned 404".into());

            assert_eq!(error.refusal, None, "{source:?}");
            assert_eq!(
                error.line,
                rox_i18n::t!("player-stream-refused", reason = "server returned 404")
            );
        }
    }

    #[test]
    fn the_short_form_names_the_source_once() {
        let refusal = |message: &str| Refusal {
            source: "plugin:demo".into(),
            name: "Demo".into(),
            message: message.to_string().into(),
            link: None,
        };

        assert_eq!(refusal("Sign in to demo").short(), "Sign in to demo");

        let short = refusal("No such track").short();
        assert!(short.contains("Demo") && short.contains("No such track"));
    }
}
