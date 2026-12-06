use gpui::SharedString;

use rox_library::lyrics::SaveError;
use rox_library::writer::{Refusal, WriteError};

/// A failed tag write as the user reads it. Every failure leaves the file as it was.
pub fn describe(error: &WriteError) -> SharedString {
    let Some(refusal) = error.refusal() else {
        return rox_i18n::t!("tag-write-failed", detail = error.detail().to_string());
    };

    match refusal {
        Refusal::Format => rox_i18n::t!("tag-write-refused-format"),

        Refusal::FragmentedMp4 => rox_i18n::t!("tag-write-refused-fragmented-mp4"),

        Refusal::Tempo => rox_i18n::t!("tag-write-refused-tempo"),

        Refusal::OpusReplayGain => rox_i18n::t!("tag-write-refused-opus-replaygain"),

        Refusal::OpusStream => rox_i18n::t!("tag-write-refused-opus-stream"),

        Refusal::OpusHeader => rox_i18n::t!("tag-write-refused-opus-header"),

        Refusal::OpusComment => rox_i18n::t!("tag-write-refused-opus-comment"),

        Refusal::OpusCover => rox_i18n::t!("tag-write-refused-opus-cover"),

        Refusal::Mp3Frame(frame) => {
            rox_i18n::t!("tag-write-refused-mp3-frame", frame = frame.clone())
        }

        Refusal::Mp4Entry => rox_i18n::t!("tag-write-refused-mp4-entry"),

        Refusal::Mp4Atom(atom) => rox_i18n::t!("tag-write-refused-mp4-atom", atom = atom.clone()),

        Refusal::HardLinked => rox_i18n::t!("tag-write-refused-hard-linked"),

        Refusal::Mp4CoverKind => rox_i18n::t!("tag-write-refused-mp4-cover-kind"),
    }
}

/// A failed lyrics save. Only a tag write has localised lines; the rest stay as they were.
pub fn describe_lyrics(error: &SaveError) -> SharedString {
    match error {
        SaveError::Tag(e) => describe(e),
        SaveError::Other(detail) => detail.clone().into(),
    }
}
