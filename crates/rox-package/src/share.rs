//! Windows signs in to any server a path names, even to ask whether a file is there. So a path from
//! outside is read as text before anything looks for it.

/// Where Windows would look for a path, read from its text alone.
#[derive(Debug, PartialEq, Eq)]
pub enum Place {
    Local,
    /// `server\share`, in lower case.
    Share(String),
    /// A device path, which can name a server in ways the text doesn't show.
    Device,
}

pub fn place(path: &str) -> Place {
    let path = path.replace('/', r"\").to_lowercase();

    if let Some(rest) = path.strip_prefix(r"\\?\") {
        return match rest.strip_prefix(r"unc\") {
            Some(rest) => share(rest),
            None if rest.as_bytes().get(1..3) == Some(br":\") => Place::Local,
            None => Place::Device,
        };
    }
    if path.starts_with(r"\\.\") || path.starts_with(r"\??\") {
        return Place::Device;
    }

    match path.strip_prefix(r"\\") {
        Some(rest) => share(rest),
        None => Place::Local,
    }
}

fn share(rest: &str) -> Place {
    let mut parts = rest.split('\\');

    match (parts.next(), parts.next()) {
        (Some(server), Some(share)) if !server.is_empty() && !share.is_empty() => {
            Place::Share(format!(r"{server}\{share}"))
        }
        _ => Place::Device,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_path_names_its_server_in_every_spelling() {
        let nas = || Place::Share(r"nas\music".into());
        for path in [
            r"\\nas\music\a.mp3",
            r"\\NAS\Music\a.mp3",
            "//nas/music/a.mp3",
            r"\/nas\music/a.mp3",
            r"\\?\UNC\nas\music\a.mp3",
            r"\\?\unc\nas\music\a.mp3",
            "//?/UNC/nas/music/a.mp3",
            r"\\nas\music\lists\..\a.mp3",
        ] {
            assert_eq!(place(path), nas(), "{path}");
        }

        for path in [
            r"\\.\UNC\nas\music\a.mp3",
            r"\\.\pipe\x",
            r"\??\UNC\nas\music\a.mp3",
            r"\\?\GLOBALROOT\Device\Mup\nas\music\a.mp3",
            r"\\\nas\music\a.mp3",
            r"\\nas",
        ] {
            assert_eq!(place(path), Place::Device, "{path}");
        }

        for path in [
            r"C:\Music\a.mp3",
            r"\\?\C:\Music\a.mp3",
            r"\Music\a.mp3",
            r"..\a.mp3",
            "a.mp3",
            "/m/a.mp3",
        ] {
            assert_eq!(place(path), Place::Local, "{path}");
        }
    }
}
