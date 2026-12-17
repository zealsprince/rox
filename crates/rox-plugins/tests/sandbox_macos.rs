#![cfg(target_os = "macos")]

//! Real confined starts. Each one runs a shell script under the profile rox would build and
//! reads back what the script could and couldn't do.

use std::collections::HashMap;
use std::io::Read;
use std::os::fd::AsFd;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::time::Duration;

use rox_plugins::process::{self, Extra};
use rox_plugins::sandbox::{self, Profile, Support};

const PROBE: &str = r#"
t() { name=$1; shift; if "$@" >/dev/null 2>&1; then echo "probe $name ok"; else echo "probe $name refused"; fi; }

t read_package /bin/cat "$PKG/data.txt"
t write_package /usr/bin/touch "$PKG/made"
t read_outside /bin/cat "$OUTSIDE/secret.txt"
t list_outside /bin/ls "$OUTSIDE"
t write_outside /usr/bin/touch "$OUTSIDE/made"
t read_granted /bin/cat "$GRANTED/track.flac"
t write_granted /usr/bin/touch "$GRANTED/made"
t write_cache /usr/bin/touch "$ROX_CACHE_DIR/made"
t write_second /usr/bin/touch "$SECOND/made"
t read_frames /bin/sh -c '/bin/cat <&3'
t connect /usr/bin/nc -z -w 2 127.0.0.1 "$PORT"
t signal_rox /bin/kill -0 "$ROX_PID"

printf '#!/bin/sh\necho hello\n' > "$ROX_CACHE_DIR/made.sh"
/bin/chmod +x "$ROX_CACHE_DIR/made.sh"
t run_cache "$ROX_CACHE_DIR/made.sh"

echo "probe done"
"#;

struct Scene {
    root: PathBuf,
    package: PathBuf,
    cache: PathBuf,
    data: PathBuf,
    granted: PathBuf,
    outside: PathBuf,
    listener: std::net::TcpListener,
}

impl Scene {
    fn new(tag: &str) -> Scene {
        // Canonical, as rox's own folders are by the time they reach a profile.
        let root = std::env::temp_dir()
            .canonicalize()
            .unwrap()
            .join(format!("rox-seatbelt-{tag}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);

        let dir = |rel: &str| {
            let path = root.join(rel);
            std::fs::create_dir_all(&path).unwrap();
            path
        };

        let package = dir("package");
        std::fs::write(package.join("probe.sh"), PROBE).unwrap();
        std::fs::write(package.join("data.txt"), "the package's own\n").unwrap();

        let granted = dir("music");
        std::fs::write(granted.join("track.flac"), "fLaC\n").unwrap();

        let outside = dir("outside");
        std::fs::write(outside.join("secret.txt"), "a key\n").unwrap();

        Scene {
            package,
            cache: dir("cache"),
            data: dir("data"),
            granted,
            outside,
            listener: std::net::TcpListener::bind("127.0.0.1:0").unwrap(),
            root,
        }
    }

    fn run(&self, profile: &Profile) -> HashMap<String, String> {
        let mut command = Command::new("/bin/sh");
        command
            .arg("probe.sh")
            .env("PKG", &self.package)
            .env("OUTSIDE", &self.outside)
            .env("GRANTED", &self.granted)
            .env("SECOND", &self.data)
            .env(
                "PORT",
                self.listener.local_addr().unwrap().port().to_string(),
            )
            .env("ROX_PID", std::process::id().to_string());

        let frames_path = self.root.join("frames");
        std::fs::write(&frames_path, b"RXF1 frames").unwrap();
        let frames = std::fs::File::open(&frames_path).unwrap();

        let (mut process, pipes) = process::spawn_confined(
            "renderer",
            "seatbelt-probe",
            command,
            &self.package,
            Extra::Handles(vec![frames.as_fd()]),
            profile,
        )
        .unwrap();

        let mut out = String::new();
        let mut stdout = pipes.stdout;
        stdout.read_to_string(&mut out).unwrap();
        drop(pipes.stdin);
        process.wait_for(Duration::from_secs(10));

        assert!(
            out.contains("probe done"),
            "the probe ran to its end:\n{out}\n{:?}",
            process.last_words(Duration::from_secs(1))
        );

        out.lines()
            .filter_map(|line| {
                let mut words = line.split(' ');
                (words.next()? == "probe").then_some(())?;
                Some((words.next()?.to_string(), words.next()?.to_string()))
            })
            .collect()
    }
}

impl Drop for Scene {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.root);
    }
}

fn sandbox_here() -> bool {
    match sandbox::support() {
        Support::Sandbox { gaps, .. } => {
            assert!(gaps.hosts, "Seatbelt can't hold a host list");
            assert!(!gaps.signals && !gaps.truncate);
            true
        }
        other => {
            eprintln!("skipping the Seatbelt probe: {other:?}");
            false
        }
    }
}

fn said(report: &HashMap<String, String>, name: &str) -> String {
    report
        .get(name)
        .unwrap_or_else(|| panic!("no {name} in {report:?}"))
        .clone()
}

#[test]
fn a_renderer_reaches_its_package_its_cache_and_what_rox_lent() {
    if !sandbox_here() {
        return;
    }

    let scene = Scene::new("renderer");
    let profile = Profile::renderer(&scene.package, &[], &scene.cache, &[], false);
    let report = scene.run(&profile);

    for allowed in ["read_package", "write_cache", "read_frames"] {
        assert_eq!(said(&report, allowed), "ok", "{allowed}: {report:?}");
    }
    for refused in [
        "write_package",
        "read_outside",
        "list_outside",
        "write_outside",
        "read_granted",
        "write_second",
        "connect",
        "signal_rox",
        "run_cache",
    ] {
        assert_eq!(said(&report, refused), "refused", "{refused}: {report:?}");
    }
}

#[test]
fn a_granted_folder_is_read_and_never_written() {
    if !sandbox_here() {
        return;
    }

    let scene = Scene::new("folder");
    let reads = [scene.granted.clone()];
    let profile = Profile::renderer(&scene.package, &[], &scene.cache, &reads, false);
    let report = scene.run(&profile);

    assert_eq!(said(&report, "read_granted"), "ok");
    assert_eq!(said(&report, "write_granted"), "refused");
    assert_eq!(said(&report, "read_outside"), "refused");
}

#[test]
fn the_network_opens_only_when_granted() {
    if !sandbox_here() {
        return;
    }

    let scene = Scene::new("network");
    let profile = Profile::renderer(&scene.package, &[], &scene.cache, &[], true);
    let report = scene.run(&profile);

    assert_eq!(said(&report, "connect"), "ok");
    assert_eq!(said(&report, "read_outside"), "refused");
}

#[test]
fn a_plugin_writes_its_home_and_its_data_folder() {
    if !sandbox_here() {
        return;
    }

    let scene = Scene::new("plugin");
    let profile = Profile::plugin(&scene.package, &[], &scene.cache, &scene.data, &[], false);
    let report = scene.run(&profile);

    for allowed in ["read_package", "write_cache", "write_second"] {
        assert_eq!(said(&report, allowed), "ok", "{allowed}: {report:?}");
    }
    for refused in ["read_outside", "write_outside", "connect", "run_cache"] {
        assert_eq!(said(&report, refused), "refused", "{refused}: {report:?}");
    }
}

#[test]
fn a_program_outside_every_grant_never_runs() {
    if !sandbox_here() {
        return;
    }

    let scene = Scene::new("program");
    // A script, since macOS kills a copy of one of its own binaries whatever the sandbox says.
    let program = scene.outside.join("say.sh");
    std::fs::write(&program, "#!/bin/sh\necho \"$1\"\n").unwrap();
    std::fs::set_permissions(
        &program,
        std::os::unix::fs::PermissionsExt::from_mode(0o755),
    )
    .unwrap();

    let mut command = Command::new(&program);
    command.arg("ran");
    let profile = Profile::renderer(&scene.package, &[], &scene.cache, &[], false);

    let (mut process, pipes) = process::spawn_confined(
        "renderer",
        "seatbelt-probe",
        command,
        &scene.package,
        Extra::None,
        &profile,
    )
    .unwrap();

    let mut out = String::new();
    let mut stdout = pipes.stdout;
    stdout.read_to_string(&mut out).unwrap();
    process.wait_for(Duration::from_secs(10));

    assert!(!out.contains("ran"), "{out}");

    // With its folder granted as an interpreter's install, the same program runs.
    let mut command = Command::new(&program);
    command.arg("ran");
    let granted = Profile::renderer(
        &scene.package,
        std::slice::from_ref(&scene.outside),
        &scene.cache,
        &[],
        false,
    );
    let (mut process, pipes) = process::spawn_confined(
        "renderer",
        "seatbelt-probe",
        command,
        &scene.package,
        Extra::None,
        &granted,
    )
    .unwrap();

    let mut out = String::new();
    let mut stdout = pipes.stdout;
    stdout.read_to_string(&mut out).unwrap();
    process.wait_for(Duration::from_secs(10));

    assert!(out.contains("ran"), "{out}");
}

#[test]
fn a_store_program_gets_its_closure_and_never_the_store() {
    let Some(program) = ["deno", "python3"]
        .iter()
        .map(|name| Path::new("/nix/var/nix/profiles/default/bin").join(name))
        .chain(std::env::var_os("HOME").map(|home| Path::new(&home).join(".nix-profile/bin/deno")))
        .find(|path| {
            path.canonicalize()
                .is_ok_and(|real| real.starts_with("/nix/store"))
        })
    else {
        eprintln!("skipping: no program from the Nix store here");
        return;
    };

    let grants = sandbox::interpreter_install(&program, Path::new("/nonexistent"), None, None);
    let own = program.canonicalize().unwrap();

    assert!(
        grants.iter().any(|grant| own.starts_with(grant)),
        "{grants:?}"
    );
    for grant in &grants {
        assert!(grant.starts_with("/nix/store"), "{grant:?}");
        assert_ne!(grant, Path::new("/nix/store"));
        assert_eq!(grant.components().count(), 4, "one store path: {grant:?}");
    }
}
