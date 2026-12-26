use gpui::SharedString;

use rox_library::lyrics::SaveError;
use rox_library::writer::{CueRefusal, CueWhy, Failure, Field, Refusal, WriteError};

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

        Refusal::OldMusepack => rox_i18n::t!("tag-write-refused-old-musepack"),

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

        Refusal::Cue(list) => cue_lines(list),

        Refusal::TextTag(tag) => rox_i18n::t!(
            "tag-write-refused-text-tag",
            field = rox_i18n::translate(&tag.label_key(), None).to_string()
        ),
    }
}

/// One line per reason, then one saying the sheet is as it was.
fn cue_lines(list: &[CueRefusal]) -> SharedString {
    let mut lines: Vec<String> = list.iter().map(|r| cue_line(r).to_string()).collect();
    lines.push(rox_i18n::t!("tag-cue-unchanged").to_string());

    lines.join("\n").into()
}

fn cue_line(refusal: &CueRefusal) -> SharedString {
    let field = refusal
        .field
        .as_ref()
        .map(field_label)
        .unwrap_or_default()
        .to_string();

    match &refusal.why {
        CueWhy::NoHome => rox_i18n::t!("tag-cue-no-home", field = field),

        CueWhy::TrackNumber => rox_i18n::t!("tag-cue-track-number"),

        CueWhy::AlbumWide => rox_i18n::t!("tag-cue-album-wide", field = field),

        CueWhy::Quote => rox_i18n::t!("tag-cue-quote", field = field),

        CueWhy::LineBreak => rox_i18n::t!("tag-cue-line-break", field = field),

        CueWhy::Unencodable { ch, encoding } => rox_i18n::t!(
            "tag-cue-unencodable",
            field = field,
            character = ch.to_string(),
            encoding = encoding.to_string()
        ),

        CueWhy::GuessedEncoding => rox_i18n::t!("tag-cue-guessed-encoding", field = field),

        CueWhy::ClearTitle => rox_i18n::t!("tag-cue-clear-title"),

        CueWhy::ClearInherited => rox_i18n::t!("tag-cue-clear-inherited", field = field),

        CueWhy::SingleTrack => rox_i18n::t!("tag-cue-single-track"),

        CueWhy::Utf16 => rox_i18n::t!("tag-cue-utf16"),

        CueWhy::DuplicateTrack => rox_i18n::t!("tag-cue-duplicate-track"),

        CueWhy::SheetChanged => rox_i18n::t!("tag-cue-sheet-changed"),

        CueWhy::LineEncoding => rox_i18n::t!("tag-cue-line-encoding"),

        CueWhy::EncodingWouldChange { encoding } => {
            rox_i18n::t!(
                "tag-cue-encoding-would-change",
                encoding = encoding.to_string()
            )
        }

        CueWhy::Cover => rox_i18n::t!("tag-cue-cover"),
    }
}

/// The name the tag editor shows for a field. A tag without one goes by its own key.
fn field_label(field: &Field) -> SharedString {
    match field {
        Field::Title => rox_i18n::t!("tags-field-title"),
        Field::Artist => rox_i18n::t!("tags-field-artist"),
        Field::Album => rox_i18n::t!("tags-field-album"),
        Field::AlbumArtist => rox_i18n::t!("tags-field-album-artist"),
        Field::Genre => rox_i18n::t!("tags-field-genre"),
        Field::Year => rox_i18n::t!("tags-field-year"),
        Field::OriginalDate => rox_i18n::t!("tags-field-original-date"),
        Field::TrackNo => rox_i18n::t!("tags-field-track"),
        Field::DiscNo => rox_i18n::t!("tags-field-disc"),
        Field::Comment => rox_i18n::t!("tags-field-comment"),
        Field::Composer => rox_i18n::t!("tags-field-composer"),
        Field::TitleSort => rox_i18n::t!("tags-field-title-sort"),
        Field::ArtistSort => rox_i18n::t!("tags-field-artist-sort"),
        Field::AlbumArtistSort => rox_i18n::t!("tags-field-album-artist-sort"),
        Field::AlbumSort => rox_i18n::t!("tags-field-album-sort"),
        Field::Lyrics => rox_i18n::t!("tags-field-lyrics"),
        Field::Rating => rox_i18n::t!("tags-field-rating"),
        Field::ReplayGain(_) => rox_i18n::t!("tags-field-replay-gain"),
        Field::Tempo => rox_i18n::t!("tags-field-tempo"),
        Field::Text(tag) => rox_i18n::translate(&tag.label_key(), None),
        Field::Custom(key) | Field::Unknown(key) => key.clone().into(),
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
            (Refusal::OldMusepack, ""),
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

    #[test]
    fn every_cue_refusal_reads_in_words_and_names_its_field() {
        rox_i18n::set_locale(Some(rox_i18n::SOURCE_LOCALE));

        let fielded = [
            CueWhy::NoHome,
            CueWhy::AlbumWide,
            CueWhy::Quote,
            CueWhy::LineBreak,
            CueWhy::Unencodable {
                ch: '🎵',
                encoding: "Shift-JIS",
            },
            CueWhy::GuessedEncoding,
            CueWhy::ClearInherited,
        ];
        let sheet_wide = [
            CueWhy::TrackNumber,
            CueWhy::ClearTitle,
            CueWhy::SingleTrack,
            CueWhy::Utf16,
            CueWhy::DuplicateTrack,
            CueWhy::SheetChanged,
            CueWhy::LineEncoding,
            CueWhy::EncodingWouldChange {
                encoding: "Shift-JIS",
            },
            CueWhy::Cover,
        ];

        let mut list: Vec<CueRefusal> = fielded
            .iter()
            .map(|why| CueRefusal {
                field: Some(Field::Composer),
                why: why.clone(),
            })
            .collect();
        list.extend(sheet_wide.iter().map(|why| CueRefusal {
            field: None,
            why: why.clone(),
        }));
        let text = describe(&WriteError::refused(Refusal::Cue(list), DETAIL.into()));
        let lines: Vec<&str> = text.lines().collect();

        assert_eq!(lines.len(), fielded.len() + sheet_wide.len() + 1);
        for (line, why) in lines.iter().zip(&fielded) {
            assert!(line.contains("Composer"), "{why:?}: {line}");
        }
        assert!(lines[4].contains('🎵') && lines[4].contains("Shift-JIS"));
        for line in &lines {
            assert!(!line.contains('⟦') && !line.is_empty(), "{line}");
        }
        assert!(!text.contains(DETAIL));
    }
}
