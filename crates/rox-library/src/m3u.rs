use rox_package::text::single_line;

use crate::playlists::ExportTrack;

pub fn to_m3u8(rows: &[ExportTrack]) -> String {
    let mut out = String::from("#EXTM3U\n");
    for row in rows {
        let secs = if row.duration_secs > 0 {
            row.duration_secs
        } else {
            -1
        };
        let display = if row.artist.is_empty() {
            row.title.clone()
        } else {
            format!("{} - {}", row.artist, row.title)
        };
        // A break in a tag would start a line the player reads as another entry.
        let display = single_line(&display, usize::MAX);
        out.push_str(&format!("#EXTINF:{secs},{display}\n"));
        out.push_str(&row.path);
        out.push('\n');
    }
    out
}

pub fn parse(text: &str) -> Vec<String> {
    let text = text.strip_prefix('\u{feff}').unwrap_or(text);
    text.lines()
        .map(str::trim)
        .filter(|line| !line.is_empty() && !line.starts_with('#'))
        .map(str::to_owned)
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn row(path: &str, artist: &str, title: &str, secs: i64) -> ExportTrack {
        ExportTrack {
            path: path.into(),
            title: title.into(),
            artist: artist.into(),
            duration_secs: secs,
        }
    }

    #[test]
    fn writes_extinf_and_paths() {
        let m3u = to_m3u8(&[
            row("/m/one.mp3", "A", "One", 210),
            row("/m/two.mp3", "", "Two", 0),
        ]);
        assert_eq!(
            m3u,
            "#EXTM3U\n\
             #EXTINF:210,A - One\n/m/one.mp3\n\
             #EXTINF:-1,Two\n/m/two.mp3\n"
        );
    }

    #[test]
    fn parse_keeps_paths_drops_directives() {
        let text = "#EXTM3U\n\
                    #EXTINF:210,A - One\n  /m/one.mp3  \n\
                    \n\
                    relative/two.mp3\n";
        assert_eq!(parse(text), ["/m/one.mp3", "relative/two.mp3"]);
    }

    #[test]
    fn round_trips_paths() {
        let rows = [
            row("/m/a.flac", "Artist", "A", 5),
            row("/m/b.flac", "Artist", "B", 6),
        ];
        let back = parse(&to_m3u8(&rows));
        assert_eq!(back, ["/m/a.flac", "/m/b.flac"]);
    }

    #[test]
    fn a_break_in_a_tag_adds_no_entry() {
        let rows = [row("/m/one.mp3", "A\0B", "One\n/m/planted.mp3", 5)];
        let m3u = to_m3u8(&rows);

        assert!(m3u.contains("#EXTINF:5,A B - One /m/planted.mp3\n"));
        assert_eq!(parse(&m3u), ["/m/one.mp3"]);

        let raw = m3u.replace("One /m/planted", "One\n/m/planted");
        assert_eq!(parse(&raw), ["/m/planted.mp3", "/m/one.mp3"]);
    }
}
