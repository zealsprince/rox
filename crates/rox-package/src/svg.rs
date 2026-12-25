//! The rules an SVG from outside rox meets before it's drawn: a plugin's icon and a workspace's
//! icon replacement alike. Parsing is the caller's, since only the app links the renderer.

pub const MAX_BYTES: u64 = 64 * 1024;

pub fn named_svg(name: &str) -> bool {
    name.to_ascii_lowercase().ends_with(".svg")
}

const READS_FILES: [&str; 3] = ["image", "feimage", "foreignobject"];

/// The SVG renderer reads an <image> or <feImage> from disk, so an icon could draw any file. Read
/// as the renderer reads it, since a prefix or an entity can spell the same element another way.
pub fn reads_files(bytes: &[u8]) -> bool {
    // The renderer unpacks gzip, which hides both the elements and the real size.
    if bytes.starts_with(&[0x1f, 0x8b]) {
        return true;
    }

    let text = String::from_utf8_lossy(bytes);
    let options = roxmltree::ParsingOptions {
        allow_dtd: true,
        ..Default::default()
    };
    let Ok(document) = roxmltree::Document::parse_with_options(&text, options) else {
        let text = text.to_ascii_lowercase();
        return READS_FILES
            .iter()
            .any(|tag| text.contains(&format!("<{tag}")));
    };

    document.descendants().any(|node| {
        let name = node.tag_name().name();
        READS_FILES.iter().any(|tag| name.eq_ignore_ascii_case(tag))
    })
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
    fn another_spelling_of_the_tag_is_found() {
        let spelled = [
            r#"<s:svg xmlns:s="http://www.w3.org/2000/svg"><s:image href="/etc/passwd"/></s:svg>"#,
            r#"<svg xmlns:s="http://www.w3.org/2000/svg"><s:feImage href="x.png"/></svg>"#,
            r#"<!DOCTYPE svg [<!ENTITY i '<s:image xmlns:s="http://www.w3.org/2000/svg" href="x"/>'>]>
               <svg xmlns="http://www.w3.org/2000/svg">&i;</svg>"#,
        ];
        for svg in spelled {
            assert!(reads_files(svg.as_bytes()), "{svg}");
        }

        assert!(reads_files(&[0x1f, 0x8b, 8, 0]), "gzip can't be told");
        assert!(reads_files(b"<svg><image"), "nor can what doesn't parse");
    }

    #[test]
    fn a_plain_drawing_with_an_entity_passes() {
        let svg = r#"<!DOCTYPE svg [<!ENTITY ns "http://www.w3.org/2000/svg">]>
            <svg xmlns="&ns;"><!-- no <image here --><path d="M0 0h1"/></svg>"#;
        assert!(!reads_files(svg.as_bytes()));
    }

    #[test]
    fn only_an_svg_name_passes() {
        assert!(named_svg("play.svg"));
        assert!(named_svg("PLAY.SVG"));
        assert!(!named_svg("play.png"));
        assert!(!named_svg("svg"));
    }
}
