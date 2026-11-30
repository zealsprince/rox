//! gpui shapes a raw line in one call that asserts it has no line break: a debug-build panic.

use std::borrow::Cow;

pub fn one_line(text: &str) -> Cow<'_, str> {
    if text.contains(['\n', '\r']) {
        Cow::Owned(text.replace(['\n', '\r'], ""))
    } else {
        Cow::Borrowed(text)
    }
}

#[cfg(test)]
mod tests {
    use super::one_line;

    #[test]
    fn line_breaks_go_and_the_rest_stays() {
        assert_eq!(
            one_line("/opt/bin:\n/usr/local/bin\r\n"),
            "/opt/bin:/usr/local/bin"
        );
        assert_eq!(one_line("\n"), "");
        assert!(matches!(
            one_line("plain"),
            std::borrow::Cow::Borrowed("plain")
        ));
    }
}
