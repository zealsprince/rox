//! What rox includes and under which licenses, read from the file every package ships.

/// Written by scripts/licenses/generate.py.
const FILE: &str = include_str!("../../../../licenses/THIRD-PARTY.txt");

/// The length of the dashed line above each part and each text, as RULE in the generator has it.
const RULE: usize = 100;

/// The generator's word for a part whose authors name no license.
pub const UNNAMED: &str = "No license named";

#[derive(Default)]
pub struct Part {
    pub name: &'static str,
    pub version: &'static str,
    pub license: &'static str,
    pub source: &'static str,
    pub repository: &'static str,
    /// Says that rox changes the part, and where the changes are.
    pub changed: &'static str,
    pub note: &'static str,
    pub texts: Vec<&'static str>,
}

impl Part {
    /// `query` in lower case.
    pub fn matches(&self, query: &str) -> bool {
        [self.name, self.license]
            .iter()
            .any(|field| field.to_lowercase().contains(query))
    }
}

/// Every part in the file's order: the ones that aren't crates, then the crates by name.
pub fn parts() -> Vec<Part> {
    parse(FILE)
}

fn parse(file: &'static str) -> Vec<Part> {
    let mut texts = Vec::new();
    let mut parts = Vec::new();

    for block in file.split("-".repeat(RULE).as_str()).skip(1) {
        // A checkout on Windows can end its lines in \r\n.
        let block = block.trim_matches(['\r', '\n']);

        match block.split_once('\n') {
            Some((title, text)) if title.starts_with("Text ") => {
                texts.push(text.trim_matches(['\r', '\n']));
            }

            _ => parts.push(part(block)),
        }
    }

    // The texts come after the parts that name them.
    parts
        .into_iter()
        .map(|(part, numbers)| Part {
            texts: numbers
                .iter()
                .filter_map(|number| texts.get(number.checked_sub(1)?).copied())
                .collect(),
            ..part
        })
        .collect()
}

fn part(body: &'static str) -> (Part, Vec<usize>) {
    let mut part = Part::default();
    let mut numbers = Vec::new();

    for line in body.lines() {
        let Some((key, value)) = line.split_once(": ") else {
            continue;
        };

        match key {
            "Name" => part.name = value,
            "Version" => part.version = value,
            "License" => part.license = value,
            "Source" => part.source = value,
            "Repository" => part.repository = value,
            "Changed" => part.changed = value,
            "Note" => part.note = value,
            "Texts" => numbers = value.split(' ').filter_map(|n| n.parse().ok()).collect(),
            _ => {}
        }
    }

    (part, numbers)
}

#[cfg(test)]
mod tests {
    use super::*;

    use std::collections::HashMap;

    use sha2::{Digest, Sha256};

    const STALE: &str = "licenses/THIRD-PARTY.txt no longer matches what rox includes. Run \
                         `direnv exec . python3 scripts/licenses/generate.py` and commit what it writes";

    const MADE_FROM: &str = include_str!("../../../../scripts/licenses/made-from.txt");
    const LOCK: &str = include_str!("../../../../Cargo.lock");
    const PROJECTM: &str = include_str!("../../../../scripts/vendor-projectm.sh");
    const TOOLCHAIN: &str = include_str!("../../../../rust-toolchain.toml");

    /// `fingerprint` in the generator, over the same three files.
    fn fingerprint(lock: &str) -> String {
        let lock = lock.replace('\r', "");
        let mut lines: Vec<String> = lock
            .split("[[package]]")
            .skip(1)
            .filter_map(|block| {
                let field = |key: &str| {
                    block.lines().find_map(|line| {
                        line.strip_prefix(key)?
                            .strip_prefix(" = \"")?
                            .strip_suffix('"')
                    })
                };

                let name = field("name")?;
                if field("source").is_none() && name.starts_with("rox") {
                    return None;
                }

                let rest = ["version", "source", "checksum"].map(|key| field(key).unwrap_or("-"));
                Some(format!("{name} {}", rest.join(" ")))
            })
            .collect();
        lines.sort();

        let pinned = |file: &'static str, keys: &'static [&'static str]| {
            file.lines()
                .filter(|line| keys.iter().any(|key| line.starts_with(key)))
                .map(str::to_string)
        };
        lines.extend(pinned(PROJECTM, &["projectm_commit=", "eval_commit="]));
        lines.extend(pinned(TOOLCHAIN, &["channel = "]));

        Sha256::digest(lines.join("\n"))
            .iter()
            .map(|byte| format!("{byte:02x}"))
            .collect()
    }

    /// The lines as the generator writes them, whatever the checkout ends them with.
    fn plain(text: &str) -> String {
        let lines: Vec<&str> = text.lines().map(str::trim_end).collect();

        lines.join("\n").trim_matches('\n').to_string()
    }

    #[test]
    fn the_file_is_made_from_the_dependencies_in_the_lock() {
        assert_eq!(MADE_FROM.trim(), fingerprint(LOCK), "\n\n{STALE}\n");
    }

    #[test]
    fn the_fingerprint_follows_dependencies_and_leaves_roxs_own_version_alone() {
        const LOCK: &str = "[[package]]\nname = \"rox\"\nversion = \"1.0.0\"\n\n\
                            [[package]]\nname = \"serde\"\nversion = \"1.0.0\"\nsource = \"registry\"\n";
        let rox = LOCK.replacen("1.0.0", "1.1.0", 1);
        let serde = LOCK.replace("1.0.0\"\nsource", "1.0.1\"\nsource");

        assert_eq!(fingerprint(LOCK), fingerprint(&rox));
        assert_ne!(fingerprint(LOCK), fingerprint(&serde));
        assert_eq!(fingerprint(LOCK), fingerprint(&LOCK.replace('\n', "\r\n")));
    }

    #[test]
    fn the_file_holds_the_license_files_kept_in_the_repo() {
        let files = [
            include_str!("../../assets/fonts/LICENSE"),
            include_str!("../../assets/fonts/OFL-MartianGrotesk.txt"),
            include_str!("../../assets/fonts/OFL-MartianMono.txt"),
            include_str!("../../assets/icons/LICENSE"),
            include_str!("../../../rox-ape/LICENSE"),
            include_str!("../../../rox-dock/LICENSE-APACHE"),
            include_str!("../../../rox-playback/hrir/LICENSE"),
        ];
        let texts: Vec<String> = parts()
            .iter()
            .flat_map(|part| part.texts.iter().map(|text| plain(text)))
            .collect();

        for file in files {
            let file = plain(file);
            let first = file.lines().next().unwrap_or_default();
            assert!(texts.contains(&file), "\n\n{STALE}. Missing: {first}\n");
        }
    }

    #[test]
    fn every_part_reads_back_whole() {
        let parts = parts();
        let named: HashMap<&str, &Part> = parts.iter().map(|part| (part.name, part)).collect();

        for part in &parts {
            assert!(!part.name.is_empty());
            assert!(!part.license.is_empty(), "{}", part.name);
            assert!(part.source.starts_with("https://"), "{}", part.name);
            assert!(!part.texts.is_empty(), "{}", part.name);
        }

        assert!(named["projectM"].texts[1].contains("GNU LESSER GENERAL PUBLIC LICENSE"));
        assert!(named["projectM"].changed.contains("patches/projectm"));
        assert!(named["symphonia"].texts[0].starts_with("Mozilla Public License"));
        assert_eq!(named["Milkdrop presets"].license, UNNAMED);
        assert!(!named.contains_key("rox-core"));
    }

    #[test]
    fn a_file_with_windows_line_ends_reads_the_same() {
        let windows: &'static str = FILE.replace('\r', "").replace('\n', "\r\n").leak();
        let (ours, theirs) = (parts(), parse(windows));

        assert_eq!(ours.len(), theirs.len());
        for (ours, theirs) in ours.iter().zip(&theirs) {
            assert_eq!(ours.name, theirs.name);
            assert_eq!(ours.source, theirs.source);
            assert_eq!(ours.texts.len(), theirs.texts.len());
            assert!(
                ours.texts
                    .iter()
                    .zip(&theirs.texts)
                    .all(|(a, b)| a.lines().eq(b.lines()))
            );
        }
    }
}
