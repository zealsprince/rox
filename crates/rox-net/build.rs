#[path = "build/identities.rs"]
mod identities;

use std::path::PathBuf;

fn main() {
    load_identities();
}

fn load_identities() {
    for key in identities::IDENTITY_KEYS {
        println!("cargo:rerun-if-env-changed={key}");
    }

    // Only when it's there: cargo reruns a script that watches a missing path on every build,
    // which rebuilt six crates each time in a checkout with no .env.
    let env_file = workspace_root().join(".env");
    if env_file.exists() {
        println!("cargo:rerun-if-changed={}", env_file.display());
    }

    for (key, value) in identities::resolve(&env_file, |key| std::env::var(key).ok()) {
        println!("cargo:rustc-env={key}={value}");
    }
}

fn workspace_root() -> PathBuf {
    let manifest =
        PathBuf::from(std::env::var_os("CARGO_MANIFEST_DIR").expect("CARGO_MANIFEST_DIR"));
    manifest
        .parent()
        .and_then(|p| p.parent())
        .expect("crates/rox-net sits two levels under the workspace root")
        .to_path_buf()
}
