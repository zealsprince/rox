//! GL isn't linked on Linux or macOS: projectM resolves it through its vendored glad.
//! Windows still needs opengl32 for the loader itself.

use std::env;
use std::path::{Path, PathBuf};

fn main() {
    let source = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../vendor/projectm");
    if !source.join("CMakeLists.txt").exists() {
        panic!(
            "vendored libprojectM is missing at {}. Run ./scripts/vendor-projectm.sh from the \
             repo root first; the nix dev shell runs it for you on entry.",
            source.display()
        );
    }

    println!(
        "cargo:rerun-if-changed={}",
        source.join(".rox-stamp").display()
    );

    let dst = cmake::Config::new(&source)
        .define("BUILD_SHARED_LIBS", "OFF")
        .define("ENABLE_PLAYLIST", "OFF")
        .define("ENABLE_SDL_UI", "OFF")
        .define("BUILD_TESTING", "OFF")
        .define("ENABLE_SYSTEM_GLM", "OFF")
        .define("ENABLE_SYSTEM_PROJECTM_EVAL", "OFF")
        .define("ENABLE_GLES", "OFF")
        // Release regardless of profile: a debug projectM misses frames at 60fps,
        // and ENABLE_DEBUG_POSTFIX would rename the libs to *d.
        .profile("Release")
        .build();

    // GNUInstallDirs picks lib64 on some distributions and lib elsewhere.
    println!("cargo:rustc-link-search=native={}/lib", dst.display());
    println!("cargo:rustc-link-search=native={}/lib64", dst.display());

    // CMake forces the "lib" prefix on Windows too, and `static=projectM-4` only
    // finds projectM-4.lib on MSVC, so the file is named verbatim.
    let mut archive = None;
    for dir in ["lib", "lib64"] {
        for name in ["libprojectM-4.a", "libprojectM-4.lib", "projectM-4.lib"] {
            if dst.join(dir).join(name).exists() {
                archive.get_or_insert(name);
            }
        }
    }
    let archive = archive.unwrap_or_else(|| {
        panic!(
            "libprojectM built but no archive was found under {}/lib or lib64",
            dst.display()
        )
    });

    let target_os = env::var("CARGO_CFG_TARGET_OS").unwrap_or_default();
    let target_env = env::var("CARGO_CFG_TARGET_ENV").unwrap_or_default();

    // Apple's ld has no `-l:file` form, so the verbatim name fails to link there. The plain name finds the same archive.
    if matches!(target_os.as_str(), "macos" | "ios") && archive == "libprojectM-4.a" {
        println!("cargo:rustc-link-lib=static=projectM-4");
    } else {
        println!("cargo:rustc-link-lib=static:+verbatim={archive}");
    }

    match target_os.as_str() {
        // projectM is C++, and rustc links neither standard library for us.
        "macos" | "ios" => println!("cargo:rustc-link-lib=dylib=c++"),
        "windows" if target_env == "msvc" => {
            println!("cargo:rustc-link-lib=dylib=opengl32");
        }
        _ => println!("cargo:rustc-link-lib=dylib=stdc++"),
    }

    println!(
        "cargo:include={}",
        Path::new(&dst).join("include").display()
    );
    println!("cargo:root={}", dst.display());
}
