use std::path::Path;

use rox_package::text::single_line;

use crate::playlists::ExportTrack;

pub fn to_xspf(rows: &[ExportTrack]) -> String {
    let mut out = String::from("<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n");
    out.push_str("<playlist version=\"1\" xmlns=\"http://xspf.org/ns/0/\">\n");
    out.push_str("  <trackList>\n");
    for row in rows {
        out.push_str("    <track>\n");
        out.push_str(&format!(
            "      <location>{}</location>\n",
            escape(&location(&row.path))
        ));
        if !row.title.is_empty() {
            out.push_str(&format!("      <title>{}</title>\n", text(&row.title)));
        }
        if !row.artist.is_empty() {
            out.push_str(&format!("      <creator>{}</creator>\n", text(&row.artist)));
        }
        if row.duration_secs > 0 {
            out.push_str(&format!(
                "      <duration>{}</duration>\n",
                row.duration_secs * 1000
            ));
        }
        out.push_str("    </track>\n");
    }
    out.push_str("  </trackList>\n");
    out.push_str("</playlist>\n");
    out
}

pub fn parse(text: &str) -> Vec<String> {
    let text = text.strip_prefix('\u{feff}').unwrap_or(text);
    let Ok(doc) = roxmltree::Document::parse(text) else {
        return Vec::new();
    };
    doc.descendants()
        .filter(|node| node.is_element() && node.tag_name().name() == "track")
        .filter_map(|track| {
            track
                .children()
                .find(|child| child.is_element() && child.tag_name().name() == "location")
                .and_then(|node| node.text())
                .map(str::trim)
                .filter(|text| !text.is_empty())
                .map(from_location)
        })
        .collect()
}

fn location(path: &str) -> String {
    let (base, fragment) = split_fragment(path);
    match url::Url::from_file_path(Path::new(base)) {
        Ok(url) => match fragment {
            Some(sub) => format!("{url}#{sub}"),
            None => url.to_string(),
        },
        Err(()) => path.to_owned(),
    }
}

fn from_location(text: &str) -> String {
    let Ok(url) = url::Url::parse(text) else {
        return text.to_owned();
    };
    if url.scheme() != "file" {
        return text.to_owned();
    }
    let Ok(path) = url.to_file_path() else {
        return text.to_owned();
    };
    let path = path.to_string_lossy().into_owned();
    match url.fragment() {
        Some(sub) if !sub.is_empty() => format!("{path}#{sub}"),
        _ => path,
    }
}

fn split_fragment(path: &str) -> (&str, Option<u16>) {
    match path.rsplit_once('#') {
        Some((base, sub)) => match sub.parse::<u16>() {
            Ok(sub) if sub > 0 => (base, Some(sub)),
            _ => (path, None),
        },
        None => (path, None),
    }
}

/// XML 1.0 has no way to write a control character, not even as a reference, so one in a tag
/// would leave a file no reader opens.
fn text(tag: &str) -> String {
    escape(&single_line(tag, usize::MAX))
}

fn escape(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    for ch in text.chars() {
        match ch {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            _ => out.push(ch),
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A rooted test path as this platform writes one, and the file URI for it.
    fn absolute(path: &str) -> String {
        match cfg!(windows) {
            true => format!("C:{}", crate::native(path)),
            false => path.to_owned(),
        }
    }

    fn uri(path: &str) -> String {
        match cfg!(windows) {
            true => format!("file:///C:{path}"),
            false => format!("file://{path}"),
        }
    }

    fn row(path: &str, artist: &str, title: &str, secs: i64) -> ExportTrack {
        ExportTrack {
            path: path.into(),
            title: title.into(),
            artist: artist.into(),
            duration_secs: secs,
        }
    }

    #[test]
    fn writes_uris_and_escapes_text() {
        let path = absolute("/m/Bad & Über/one two.mp3");
        let xspf = to_xspf(&[row(&path, "A & B", "One", 210)]);
        let location = uri("/m/Bad%20&amp;%20%C3%9Cber/one%20two.mp3");
        assert!(
            xspf.contains(&format!("<location>{location}</location>")),
            "{xspf}"
        );
        assert!(xspf.contains("<title>One</title>"));
        assert!(xspf.contains("<creator>A &amp; B</creator>"));
        assert!(xspf.contains("<duration>210000</duration>"));
        assert_eq!(parse(&xspf), [path]);
    }

    #[test]
    fn empty_fields_write_no_elements() {
        let xspf = to_xspf(&[row("/m/one.mp3", "", "", 0)]);
        assert!(!xspf.contains("<title>"));
        assert!(!xspf.contains("<creator>"));
        assert!(!xspf.contains("<duration>"));
    }

    #[test]
    fn round_trips_paths_in_order() {
        let (a, b) = (absolute("/m/a.flac"), absolute("/m/b.flac"));
        let rows = [row(&a, "Artist", "A", 5), row(&b, "Artist", "B", 6)];
        assert_eq!(parse(&to_xspf(&rows)), [a, b]);
    }

    #[test]
    fn a_cue_fragment_round_trips() {
        let path = absolute("/m/Album/disc.flac#3");
        let xspf = to_xspf(&[row(&path, "X", "Three", 180)]);
        let location = uri("/m/Album/disc.flac#3");
        assert!(
            xspf.contains(&format!("<location>{location}</location>")),
            "{xspf}"
        );
        assert_eq!(parse(&xspf), [path]);
    }

    #[test]
    fn a_non_file_location_comes_back_verbatim() {
        let text = "<playlist xmlns=\"http://xspf.org/ns/0/\"><trackList>\
                    <track><location>http://stream.example/live.ogg</location></track>\
                    <track><location>sub/relative.mp3</location></track>\
                    </trackList></playlist>";
        assert_eq!(
            parse(text),
            ["http://stream.example/live.ogg", "sub/relative.mp3"]
        );
    }

    #[test]
    fn a_document_without_the_namespace_still_parses() {
        let text = format!(
            "<playlist version=\"1\"><trackList>\
             <track><location>{}</location><title>One</title></track>\
             </trackList></playlist>",
            uri("/m/one.mp3")
        );
        assert_eq!(parse(&text), [absolute("/m/one.mp3")]);
    }

    #[test]
    fn malformed_xml_yields_nothing() {
        assert!(parse("<playlist><trackList>").is_empty());
    }

    #[test]
    fn a_control_character_in_a_tag_leaves_the_file_readable() {
        let rows = [row("/m/one.mp3", "Gen\u{1b}[31m", "NUL\0HERE\u{7}", 5)];
        let xspf = to_xspf(&rows);

        assert!(xspf.contains("<title>NUL HERE</title>"));
        assert_eq!(parse(&xspf), ["/m/one.mp3"]);

        // Raw control characters, as an unescaping writer would emit them. No reader accepts them.
        let raw = xspf.replace("NUL HERE", "NUL\0HERE\u{7}");
        assert!(parse(&raw).is_empty());
    }
}
