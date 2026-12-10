//! Where rox is published, and the last 1.x release a rox 2 data folder can come from.

/// The repository as `owner/name`. A macro so `concat!` can build constants from it.
#[macro_export]
macro_rules! repo_slug {
    () => {
        "zealsprince/rox"
    };
}

/// The repository's web address, with `$path` appended.
#[macro_export]
macro_rules! repo_url {
    ($path:literal) => {
        concat!("https://github.com/", $crate::repo_slug!(), $path)
    };
}

pub const REPO: &str = repo_url!("");

/// The only 1.x release whose data folder rox 2 adopts. Anything older is sent here first.
pub const LAST_V1: &str = "1.36.5";

/// Release tags carry a leading `v`.
pub fn tag(version: &str) -> String {
    format!("v{version}")
}

pub fn release_page(tag: &str) -> String {
    format!("{REPO}/releases/tag/{tag}")
}

pub fn releases_page() -> String {
    format!("{REPO}/releases")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_release_page_names_the_tag() {
        assert_eq!(
            release_page(&tag(LAST_V1)),
            "https://github.com/zealsprince/rox/releases/tag/v1.36.5"
        );
    }
}
