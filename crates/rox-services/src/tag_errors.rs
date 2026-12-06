use gpui::SharedString;

use rox_library::lyrics::SaveError;
use rox_library::writer::{Failure, Refusal, WriteError};

/// A failed tag write as the user reads it. Every failure leaves the file as it was.
pub fn describe(error: &WriteError) -> SharedString {
    if let Some(failure) = error.failure() {
        return failed(failure, error.detail());
    }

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

/// The detail is the reader's or the system's own text, kept as it came.
fn failed(failure: &Failure, detail: &str) -> SharedString {
    let detail = detail.to_string();

    match failure {
        Failure::Missing => rox_i18n::t!("tag-write-failed-missing"),

        Failure::NotAFile => rox_i18n::t!("tag-write-failed-not-a-file"),

        Failure::Unreadable => rox_i18n::t!("tag-write-failed-unreadable", detail = detail),

        Failure::ReadOnly => rox_i18n::t!("tag-write-failed-read-only"),

        Failure::FolderReadOnly => rox_i18n::t!("tag-write-failed-folder-read-only"),

        Failure::DiskFull => rox_i18n::t!("tag-write-failed-disk-full"),

        Failure::Copy => rox_i18n::t!("tag-write-failed-copy", detail = detail),

        Failure::Write => rox_i18n::t!("tag-write-failed-write", detail = detail),

        Failure::Verify => rox_i18n::t!("tag-write-failed-verify", detail = detail),

        Failure::Replace => rox_i18n::t!("tag-write-failed-replace", detail = detail),

        Failure::Crashed => rox_i18n::t!("tag-write-failed-crashed"),
    }
}

/// A failed lyrics save. Only a tag write has localised lines; the rest stay as they were.
pub fn describe_lyrics(error: &SaveError) -> SharedString {
    match error {
        SaveError::Tag(e) => describe(e),
        SaveError::Other(detail) => detail.clone().into(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const DETAIL: &str = "verify: Title read back None";

    #[test]
    fn every_failure_and_refusal_reads_in_words() {
        rox_i18n::set_locale(Some(rox_i18n::SOURCE_LOCALE));

        let failures = [
            (Failure::Missing, false),
            (Failure::NotAFile, false),
            (Failure::Unreadable, true),
            (Failure::ReadOnly, false),
            (Failure::FolderReadOnly, false),
            (Failure::DiskFull, false),
            (Failure::Copy, true),
            (Failure::Write, true),
            (Failure::Verify, true),
            (Failure::Replace, true),
            (Failure::Crashed, false),
        ];
        for (failure, carries) in failures {
            let line = describe(&WriteError::failed(failure.clone(), DETAIL.into()));

            assert!(!line.contains('⟦'), "{failure:?}: {line}");
            assert_eq!(line.contains(DETAIL), carries, "{failure:?}: {line}");
        }

        let refusals = [
            (Refusal::Format, ""),
            (Refusal::FragmentedMp4, ""),
            (Refusal::Tempo, ""),
            (Refusal::OpusReplayGain, ""),
            (Refusal::OpusStream, ""),
            (Refusal::OpusHeader, ""),
            (Refusal::OpusComment, ""),
            (Refusal::OpusCover, ""),
            (Refusal::Mp3Frame("TDRC".into()), "TDRC"),
            (Refusal::Mp4Entry, ""),
            (Refusal::Mp4Atom("©wrk".into()), "©wrk"),
            (Refusal::HardLinked, ""),
            (Refusal::Mp4CoverKind, ""),
        ];
        for (refusal, argument) in refusals {
            let line = describe(&WriteError::refused(refusal.clone(), DETAIL.into()));

            assert!(!line.contains('⟦'), "{refusal:?}: {line}");
            assert!(line.contains(argument), "{refusal:?}: {line}");
            assert!(!line.contains(DETAIL), "{refusal:?}: {line}");
        }
    }
}
