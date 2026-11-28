//! The repo's own documents: none emptied, and none linking to a file that
//! isn't there. fmt, clippy and the tests all pass on a README a bad merge
//! wiped to nothing, so this is what catches it.

use std::path::{Path, PathBuf};

/// Less than this and a document was cut to a stub.
const MIN_BYTES: u64 = 300;

fn root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../..")
}

fn walk(dir: &Path, out: &mut Vec<PathBuf>) {
    for entry in std::fs::read_dir(dir).expect("a readable folder") {
        let path = entry.expect("a readable entry").path();
        if path.is_dir() {
            walk(&path, out);
        } else {
            out.push(path);
        }
    }
}

/// README.md, every README_*.md and SECURITY.md at the top, and every file
/// under docs/.
fn documents() -> Vec<PathBuf> {
    let root = root();
    let mut out: Vec<PathBuf> = std::fs::read_dir(&root)
        .expect("the repo root")
        .map(|entry| entry.expect("a readable entry").path())
        .filter(|path| {
            let name = path
                .file_name()
                .map(|name| name.to_string_lossy().into_owned())
                .unwrap_or_default();
            name == "README.md"
                || name == "SECURITY.md"
                || (name.starts_with("README_") && name.ends_with(".md"))
        })
        .collect();
    walk(&root.join("docs"), &mut out);
    out.sort();
    out
}

/// The relative targets of a markdown file's inline links, `](target)`,
/// without any `#anchor`. Web, mail and in-page links are left out.
fn relative_links(text: &str) -> Vec<String> {
    let mut out = Vec::new();
    let mut rest = text;

    while let Some(at) = rest.find("](") {
        rest = &rest[at + 2..];
        let Some(end) = rest.find(')') else {
            break;
        };
        let target = rest[..end].split_whitespace().next().unwrap_or_default();
        let path = target.split('#').next().unwrap_or_default();

        let outside = ["http://", "https://", "mailto:"]
            .iter()
            .any(|scheme| target.starts_with(scheme));
        if !outside && !path.is_empty() && !path.contains('<') {
            out.push(path.to_string());
        }
    }
    out
}

#[test]
fn no_document_is_empty_or_cut_to_a_stub() {
    let documents = documents();
    assert!(
        documents.iter().any(|path| path.ends_with("README.md")),
        "the walk found the README"
    );

    let short: Vec<String> = documents
        .iter()
        .filter(|path| std::fs::metadata(path).map_or(0, |meta| meta.len()) < MIN_BYTES)
        .map(|path| path.display().to_string())
        .collect();
    assert!(
        short.is_empty(),
        "these are empty or under {MIN_BYTES} bytes: {short:#?}"
    );
}

#[test]
fn every_relative_link_between_documents_finds_its_file() {
    let mut broken = Vec::new();

    for path in documents()
        .iter()
        .filter(|path| path.extension().is_some_and(|ext| ext == "md"))
    {
        let text = std::fs::read_to_string(path).expect("a readable document");
        let dir = path.parent().expect("a file in a folder");

        for link in relative_links(&text) {
            if !dir.join(&link).exists() {
                broken.push(format!("{}: {link}", path.display()));
            }
        }
    }

    assert!(broken.is_empty(), "these links find nothing: {broken:#?}");
}

#[test]
fn a_link_reads_without_its_anchor_and_skips_the_web() {
    let text = "See [the guide](docs/guide.md#setup), [a site](https://example.com), \
                [here](#top) and [code](../src/lib.rs \"title\").";
    assert_eq!(relative_links(text), ["docs/guide.md", "../src/lib.rs"]);
}
