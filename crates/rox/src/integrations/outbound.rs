use rox_package::text::single_line;

use super::media_controls::NowPlayingMeta;

/// A media widget or a notification has no use for more, and the bus would carry it all.
const FIELD_BYTES: usize = 1024;

/// An Icecast server reads the song from the query string of a GET.
const SONG_BYTES: usize = 1024;

impl NowPlayingMeta {
    /// Tags on their way to MPRIS and notifications. D-Bus strings can't hold a NUL: zbus 5
    /// sends one and the bus daemon hangs up, and souvlaki unwraps the error zbus 3 returns.
    pub(crate) fn outbound(self) -> NowPlayingMeta {
        NowPlayingMeta {
            title: single_line(&self.title, FIELD_BYTES),
            artist: single_line(&self.artist, FIELD_BYTES),
            album: single_line(&self.album, FIELD_BYTES),
            ..self
        }
    }
}

/// The song a broadcast announces, which the server hands on to every listener.
pub(crate) fn song(text: &str) -> String {
    single_line(text, SONG_BYTES)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn meta(title: &str) -> NowPlayingMeta {
        NowPlayingMeta {
            title: title.into(),
            artist: "Gen\0Two".into(),
            album: "Gen\nLive".into(),
            duration: None,
        }
    }

    #[test]
    fn no_nul_or_break_reaches_the_bus() {
        let sent = meta("NUL\0HERE").outbound();

        assert_eq!(sent.title, "NUL HERE");
        assert_eq!(sent.artist, "Gen Two");
        assert_eq!(sent.album, "Gen Live");
    }

    #[test]
    fn a_long_title_is_cut_before_the_bus() {
        let sent = meta(&"A".repeat(6_000)).outbound();

        assert_eq!(sent.title.len(), FIELD_BYTES);
    }

    #[test]
    fn the_notice_keeps_its_own_line_between_artist_and_album() {
        let notice = super::super::notifications::Notice::of(&meta("CTRL\nBELL\u{7}").outbound());

        assert_eq!(notice.summary, "CTRL BELL");
        assert_eq!(notice.body, "Gen Two\nGen Live");
    }

    #[test]
    fn a_broadcast_song_is_one_short_line() {
        assert_eq!(song("Gen - NUL\0HERE\r\n"), "Gen - NUL HERE");
        assert_eq!(song(&"A".repeat(6_000)).len(), SONG_BYTES);
    }
}
