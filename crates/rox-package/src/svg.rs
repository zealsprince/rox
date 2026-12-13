//! The rules an SVG from outside rox meets before it's drawn: a plugin's icon and a workspace's
//! icon replacement alike. Parsing is the caller's, since only the app links the renderer.

pub const MAX_BYTES: u64 = 64 * 1024;

pub fn named_svg(name: &str) -> bool {
    name.to_ascii_lowercase().ends_with(".svg")
}

/// The SVG renderer reads an <image> or <feImage> from disk, so an icon could draw any file.
pub fn reads_files(bytes: &[u8]) -> bool {
    let text = String::from_utf8_lossy(bytes).to_ascii_lowercase();

    ["<image", "<feimage", "<foreignobject"]
        .iter()
        .any(|tag| text.contains(tag))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_tag_that_reads_a_file_is_found_in_any_case() {
        for svg in [
            r#"<svg><image href="/etc/passwd"/></svg>"#,
            r#"<svg><filter><feImage href="x.png"/></filter></svg>"#,
            r#"<svg><ForeignObject/></svg>"#,
        ] {
            assert!(reads_files(svg.as_bytes()), "{svg}");
        }

        assert!(!reads_files(br#"<svg><path d="M0 0h1"/></svg>"#));
    }

    #[test]
    fn only_an_svg_name_passes() {
        assert!(named_svg("play.svg"));
        assert!(named_svg("PLAY.SVG"));
        assert!(!named_svg("play.png"));
        assert!(!named_svg("svg"));
    }
}
