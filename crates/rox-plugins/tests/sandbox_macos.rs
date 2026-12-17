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

t write_xcrun /usr/bin/touch "$USER_TEMP/xcrun_db-rox-probe-$ROX_PID"
t read_xcrun /bin/cat "$USER_TEMP/xcrun_db"
echo "probe xcrun_db $xcrun_db"

t list_brew /bin/ls "$BREW"
t list_brew_etc /bin/ls "$BREW/etc"
t list_brew_var /bin/ls "$BREW/var"
t list_brew_bin /bin/ls "$BREW/bin"
t list_usr_local /bin/ls /usr/local
t list_usr /bin/ls /usr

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
    user_temp: PathBuf,
}

/// One of the per-user folders macOS keeps under `/var/folders`.
fn user_dir(name: &str) -> PathBuf {
    let out = Command::new("/usr/bin/getconf").arg(name).output().unwrap();
    let path = String::from_utf8(out.stdout).unwrap();

    Path::new(path.trim()).canonicalize().unwrap()
}

fn homebrew() -> Option<PathBuf> {
    ["/opt/homebrew", "/usr/local"]
        .iter()
        .map(PathBuf::from)
        .find(|prefix| prefix.join("etc").is_dir() && prefix.join("var").is_dir())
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
            user_temp: user_dir("DARWIN_USER_TEMP_DIR"),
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
            .env("USER_TEMP", &self.user_temp)
            .env(
                "BREW",
                homebrew().unwrap_or_else(|| self.outside.join("no-homebrew")),
            )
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
                let mut words = line.splitn(3, ' ');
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

#[test]
fn xcruns_shared_cache_is_out_of_reach_and_the_shims_still_run() {
    if !sandbox_here() {
        return;
    }

    let scene = Scene::new("xcrun");
    // With no developer tools a shim asks the user to install them, so it's only run where the
    // tools are.
    let shim = Path::new("/usr/bin/python3");
    let tools = std::fs::read_link("/var/db/xcode_select_link")
        .is_ok_and(|dir| dir.join("usr/bin/python3").is_file());
    let interpreter = match tools {
        true => sandbox::interpreter_install(shim, &scene.package, None, None),
        false => Vec::new(),
    };

    let shared = scene.user_temp.join("xcrun_db");
    let before = std::fs::read(&shared).ok();

    let profile = Profile::renderer(&scene.package, &interpreter, &scene.cache, &[], false);
    let report = scene.run(&profile);

    assert_eq!(said(&report, "write_xcrun"), "refused", "{report:?}");
    assert_eq!(said(&report, "read_xcrun"), "refused", "{report:?}");
    assert_eq!(
        said(&report, "xcrun_db"),
        scene.cache.join("xcrun_db").to_string_lossy()
    );

    if !tools {
        eprintln!("skipping the shim: no developer tools here");
        return;
    }

    let mut command = Command::new(shim);
    command.args(["-c", "print('ran')"]);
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
    process.wait_for(Duration::from_secs(20));

    assert!(out.contains("ran"), "{out}");
    assert!(
        scene.cache.join("xcrun_db").is_file(),
        "xcrun kept its cache in the package's own folder"
    );
    assert_eq!(std::fs::read(&shared).ok(), before, "the shared cache");
}

#[test]
fn a_homebrew_prefix_gives_programs_and_never_its_etc_or_var() {
    if !sandbox_here() {
        return;
    }
    let Some(prefix) = homebrew() else {
        eprintln!("skipping: no Homebrew prefix with etc and var here");
        return;
    };

    let scene = Scene::new("homebrew");
    let profile = Profile::renderer(&scene.package, &[], &scene.cache, &[], true);
    let report = scene.run(&profile);

    for refused in [
        "list_brew",
        "list_brew_etc",
        "list_brew_var",
        "list_usr_local",
        "list_usr",
    ] {
        assert_eq!(said(&report, refused), "refused", "{refused}: {report:?}");
    }
    assert_eq!(said(&report, "list_brew_bin"), "ok", "{report:?}");

    // Homebrew's Python finds its certificates under etc, and that one file is readable with
    // the network.
    let python = prefix.join("bin/python3");
    if !python.is_file() {
        eprintln!("skipping Homebrew's Python: it isn't installed");
        return;
    }

    let script = "import ssl; file = ssl.get_default_verify_paths().cafile; open(file).read(64); ssl.create_default_context(); print('ran', file)";
    let run = |network: bool| {
        let mut command = Command::new(&python);
        command.args(["-c", script]);
        let profile = Profile::renderer(&scene.package, &[], &scene.cache, &[], network);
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
        process.wait_for(Duration::from_secs(20));

        out
    };

    let out = run(true);
    assert!(out.contains("ran"), "{out}");
    if out.contains("/etc/") {
        assert!(
            !run(false).contains("ran"),
            "its etc file without the network"
        );
    }
}
