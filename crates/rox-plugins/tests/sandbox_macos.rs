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

t list_user_cache /bin/ls "$USER_CACHE"
t list_shared_metal /bin/ls "$USER_CACHE/com.apple.metal"
t write_own_cache /usr/bin/touch "$USER_CACHE/$DIRHELPER_USER_DIR_SUFFIX/made"
echo "probe suffix ${DIRHELPER_USER_DIR_SUFFIX:-none}"

if [ -n "$SURFACE" ]; then
  "$PKG/lookup" --exact a_surface_is_looked_up_for_the_probe >/dev/null 2>&1
  echo "probe lookup_surface $?"
fi

if [ -n "$ROX_PROXY" ]; then
  t proxy_listed /usr/bin/curl -sS -f -m 5 -o "$ROX_CACHE_DIR/got" -x "$ROX_PROXY" "http://radio.example.net:$UPSTREAM/live"
  t proxy_unlisted /usr/bin/curl -sS -f -m 5 -x "$ROX_PROXY" "http://other.example.net:$UPSTREAM/live"
  t past_proxy /usr/bin/nc -z -w 2 127.0.0.1 "$UPSTREAM"
  /bin/cat "$ROX_CACHE_DIR/got" 2>/dev/null | /usr/bin/sed 's/^/probe got /'
fi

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
    user_cache: PathBuf,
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
            user_cache: user_dir("DARWIN_USER_CACHE_DIR"),
            user_temp: user_dir("DARWIN_USER_TEMP_DIR"),
            root,
        }
    }

    fn command(&self) -> Command {
        let mut command = Command::new("/bin/sh");
        command
            .arg("probe.sh")
            .env("PKG", &self.package)
            .env("OUTSIDE", &self.outside)
            .env("GRANTED", &self.granted)
            .env("SECOND", &self.data)
            .env("USER_CACHE", &self.user_cache)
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

        command
    }

    fn run(&self, profile: &Profile) -> HashMap<String, String> {
        self.run_command(self.command(), profile)
    }

    fn run_command(&self, command: Command, profile: &Profile) -> HashMap<String, String> {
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

        report(&out)
    }
}

fn report(out: &str) -> HashMap<String, String> {
    out.lines()
        .filter_map(|line| {
            let mut words = line.splitn(3, ' ');
            (words.next()? == "probe").then_some(())?;
            Some((words.next()?.to_string(), words.next()?.to_string()))
        })
        .collect()
}

impl Drop for Scene {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.root);

        // A renderer's own folder under the user's cache folder is made at each start and named
        // for its cache path.
        let renderer = Profile::renderer(&self.package, &[], &self.cache, &[], false);
        if let Some(suffix) = renderer.user_dir_suffix() {
            let _ = std::fs::remove_dir_all(self.user_cache.join(suffix));
        }
    }
}

fn sandbox_here() -> bool {
    match sandbox::support() {
        Support::Sandbox { gaps, .. } => {
            assert!(!gaps.hosts && !gaps.signals && !gaps.truncate);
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

#[test]
fn a_renderers_shader_cache_is_its_own_and_the_shared_one_is_out_of_reach() {
    if !sandbox_here() {
        return;
    }

    let scene = Scene::new("metal");
    let profile = Profile::renderer(&scene.package, &[], &scene.cache, &[], false);
    let suffix = profile.user_dir_suffix().unwrap();
    let report = scene.run(&profile);

    assert_eq!(said(&report, "suffix"), suffix);
    assert_eq!(said(&report, "write_own_cache"), "ok", "{report:?}");
    assert_eq!(said(&report, "list_user_cache"), "refused", "{report:?}");
    if scene.user_cache.join("com.apple.metal").is_dir() {
        assert_eq!(said(&report, "list_shared_metal"), "refused", "{report:?}");
    }

    // A plugin draws nothing and gets no folder there at all.
    let plugin = Profile::plugin(&scene.package, &[], &scene.cache, &scene.data, &[], false);
    let report = scene.run(&plugin);
    assert_eq!(said(&report, "suffix"), "none");
    assert_eq!(said(&report, "write_own_cache"), "refused", "{report:?}");
}

mod surface {
    //! A surface any process of the user can look up by id, which is what a Syphon server makes.

    use std::ffi::c_void;

    type Ref = *const c_void;

    #[link(name = "CoreFoundation", kind = "framework")]
    unsafe extern "C" {
        static kCFTypeDictionaryKeyCallBacks: c_void;
        static kCFTypeDictionaryValueCallBacks: c_void;
        static kCFBooleanTrue: Ref;

        fn CFDictionaryCreateMutable(
            allocator: Ref,
            capacity: isize,
            keys: *const c_void,
            values: *const c_void,
        ) -> Ref;
        fn CFDictionarySetValue(dictionary: Ref, key: Ref, value: Ref);
        fn CFNumberCreate(allocator: Ref, kind: isize, value: *const c_void) -> Ref;
        fn CFRelease(object: Ref);
    }

    #[link(name = "IOSurface", kind = "framework")]
    unsafe extern "C" {
        static kIOSurfaceWidth: Ref;
        static kIOSurfaceHeight: Ref;
        static kIOSurfaceBytesPerElement: Ref;
        static kIOSurfaceIsGlobal: Ref;

        fn IOSurfaceCreate(properties: Ref) -> Ref;
        fn IOSurfaceGetID(surface: Ref) -> u32;
        fn IOSurfaceLookup(id: u32) -> Ref;
    }

    const INT32: isize = 3;

    pub struct Global(Ref);

    impl Global {
        pub fn new() -> Global {
            unsafe {
                let properties = CFDictionaryCreateMutable(
                    std::ptr::null(),
                    0,
                    &kCFTypeDictionaryKeyCallBacks,
                    &kCFTypeDictionaryValueCallBacks,
                );

                for (key, value) in [
                    (kIOSurfaceWidth, 16i32),
                    (kIOSurfaceHeight, 16),
                    (kIOSurfaceBytesPerElement, 4),
                ] {
                    let number = CFNumberCreate(std::ptr::null(), INT32, (&raw const value).cast());
                    CFDictionarySetValue(properties, key, number);
                    CFRelease(number);
                }
                CFDictionarySetValue(properties, kIOSurfaceIsGlobal, kCFBooleanTrue);

                let surface = IOSurfaceCreate(properties);
                CFRelease(properties);
                assert!(!surface.is_null(), "the test made a surface");

                Global(surface)
            }
        }

        pub fn id(&self) -> u32 {
            unsafe { IOSurfaceGetID(self.0) }
        }
    }

    impl Drop for Global {
        fn drop(&mut self) {
            unsafe { CFRelease(self.0) }
        }
    }

    pub fn found(id: u32) -> bool {
        unsafe {
            let surface = IOSurfaceLookup(id);
            if surface.is_null() {
                return false;
            }

            CFRelease(surface);
            true
        }
    }
}

/// Exit codes of their own, so a program the sandbox never let start isn't read as a refusal.
const FOUND: i32 = 40;
const NOT_FOUND: i32 = 41;

/// The probe runs a copy of this test program for the lookup, since no system tool does one.
/// Run with the rest it has no id and does nothing.
#[test]
fn a_surface_is_looked_up_for_the_probe() {
    let Some(id) = std::env::var("SURFACE").ok().and_then(|id| id.parse().ok()) else {
        return;
    };

    std::process::exit(if surface::found(id) { FOUND } else { NOT_FOUND });
}

#[test]
fn a_renderer_never_looks_up_another_programs_surface() {
    if !sandbox_here() {
        return;
    }

    let scene = Scene::new("surface");
    let lookup = scene.package.join("lookup");
    std::fs::copy(std::env::current_exe().unwrap(), &lookup).unwrap();

    let global = surface::Global::new();
    let id = global.id().to_string();

    // Outside the sandbox the same program finds it, so a refusal below is the profile's.
    let free = Command::new(&lookup)
        .args(["--exact", "a_surface_is_looked_up_for_the_probe"])
        .env("SURFACE", &id)
        .output()
        .unwrap();
    assert_eq!(free.status.code(), Some(FOUND), "{free:?}");

    let profile = Profile::renderer(&scene.package, &[], &scene.cache, &[], false);
    let mut command = scene.command();
    command.env("SURFACE", &id);
    let report = scene.run_command(command, &profile);

    assert_eq!(
        said(&report, "lookup_surface"),
        NOT_FOUND.to_string(),
        "{report:?}"
    );
}

/// The files-probe fixture, confined as rox confines a plugin whose card names `written`.
fn files_host(tmp: &Path, tag: &str, written: &Path) -> Option<rox_plugins::Host> {
    use rox_plugins::files::{Handover, Root};
    use rox_plugins::{HostConfig, Kind, manifest};

    let source = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/files-probe");
    let own = tmp.join("hosts").join(tag);
    let dir = own.join("plugin");
    std::fs::create_dir_all(&dir).unwrap();
    for name in ["probe.py", "plugin.json"] {
        std::fs::copy(source.join(name), dir.join(name)).unwrap();
    }

    let manifest = manifest::load(&dir, Kind::Plugin).expect("the fixture's manifest loads");
    let command = match manifest::entry_for(&manifest, &dir) {
        Ok(command) => command,
        Err(e) => {
            eprintln!("skipping the files probe: {e}");
            return None;
        }
    };

    let interpreter =
        sandbox::interpreter_install(Path::new(command.get_program()), &dir, None, None);
    let (home, data) = (own.join("home"), own.join("data"));
    let written_text = written.to_string_lossy();
    let reads = vec![sandbox::chosen_folder(&written_text, None, None).unwrap()];
    let profile = Profile::plugin(&dir, &interpreter, &home, &data, &reads, false);

    let config = serde_json::json!({ "folder": written });
    let mut config = HostConfig::new(dir, manifest, config, data);
    config.confine = Some(profile);
    config.files = Some(std::sync::Arc::new(Handover::new(
        vec![Root {
            name: "config:folder".into(),
            path: written.to_path_buf(),
        }],
        None,
        None,
    )));

    Some(rox_plugins::Host::new(config))
}

#[test]
fn a_confined_plugin_reads_its_folder_through_rox_and_nothing_past_it() {
    if !sandbox_here() {
        return;
    }

    let tmp = tempfile::tempdir().unwrap();
    let real = tmp.path().canonicalize().unwrap();

    let sheets = real.join("sheets");
    std::fs::create_dir_all(sheets.join("sub")).unwrap();
    std::fs::write(sheets.join("song.lrc"), "a line\n").unwrap();
    std::fs::write(sheets.join("sub/deep.lrc"), "deeper\n").unwrap();

    let outside = real.join("outside");
    std::fs::create_dir_all(&outside).unwrap();
    std::fs::write(outside.join("secret.txt"), "a key\n").unwrap();
    std::os::unix::fs::symlink(outside.join("secret.txt"), sheets.join("escape.lrc")).unwrap();

    // Two spellings that aren't the folder's real path: the temp folder as the system names
    // it, which on macOS runs through the `/var` link, and a link of the test's own.
    let through_var = tmp.path().join("sheets");
    let link = real.join("link");
    std::os::unix::fs::symlink(&sheets, &link).unwrap();

    for (tag, written) in [("real", &sheets), ("var", &through_var), ("link", &link)] {
        let Some(host) = files_host(&real, tag, written) else {
            return;
        };
        host.ensure()
            .expect("hello answers from inside the sandbox");

        let text = |path: &Path| path.to_string_lossy().into_owned();
        let asked = serde_json::json!({
            "list": [text(&sheets), text(written), text(&outside)],
            "open": [
                text(&sheets.join("song.lrc")),
                text(&written.join("sub/deep.lrc")),
                text(&sheets.join("escape.lrc")),
                text(&outside.join("secret.txt")),
            ],
            "direct": [
                text(&sheets.join("song.lrc")),
                text(&written.join("sub/deep.lrc")),
                text(&sheets.join("escape.lrc")),
                text(&outside.join("secret.txt")),
            ],
        });
        let got = host
            .call("probe.run", asked, Duration::from_secs(20))
            .unwrap_or_else(|e| panic!("{tag}: {e}"));
        host.stop("test over");

        // Asked in either spelling, rox lists and opens the folder and answers its real path,
        // which is the one the profile names.
        let deep = text(&sheets.join("sub/deep.lrc"));
        for spelling in [&sheets, written] {
            let list = &got["list"][text(spelling)];
            assert_eq!(list["path"], text(&sheets), "{tag}: {got:#}");
            assert_eq!(
                list["names"],
                serde_json::json!(["song.lrc", "sub"]),
                "{tag}: the link out of the folder is left out: {got:#}"
            );
        }
        let opened = &got["open"][text(&written.join("sub/deep.lrc"))];
        assert_eq!(opened["path"], deep, "{tag}: {got:#}");
        assert_eq!(opened["text"], "deeper\n", "{tag}: {got:#}");
        assert_eq!(
            got["open"][text(&sheets.join("song.lrc"))]["text"],
            "a line\n",
            "{tag}: {got:#}"
        );

        // The sandbox opens the same files with no word to rox.
        assert_eq!(
            got["direct"][text(&written.join("sub/deep.lrc"))]["text"],
            "deeper\n",
            "{tag}: {got:#}"
        );

        // Past the folder, and through a link that leaves it, rox refuses and so does the
        // sandbox.
        let refused = rox_plugins::files::REFUSED;
        assert_eq!(
            got["list"][text(&outside)]["refused"],
            refused,
            "{tag}: {got:#}"
        );
        for past in [outside.join("secret.txt"), sheets.join("escape.lrc")] {
            assert_eq!(
                got["open"][text(&past)]["refused"],
                refused,
                "{tag}: {got:#}"
            );
            assert_eq!(
                got["direct"][text(&past)]["blocked"],
                "PermissionError",
                "{tag}: {got:#}"
            );
        }
    }
}

/// Names that resolve to public addresses, every one of which is the test's own server.
struct Stand {
    names: HashMap<String, std::net::IpAddr>,
    server: std::net::SocketAddr,
}

impl rox_plugins::proxy::Net for Stand {
    fn resolve(&self, host: &str, _port: u16) -> std::io::Result<Vec<std::net::IpAddr>> {
        self.names
            .get(host)
            .map(|ip| vec![*ip])
            .ok_or_else(|| std::io::Error::new(std::io::ErrorKind::NotFound, "unknown name"))
    }

    fn connect(
        &self,
        _to: std::net::SocketAddr,
        timeout: Duration,
    ) -> std::io::Result<std::net::TcpStream> {
        std::net::TcpStream::connect_timeout(&self.server, timeout)
    }
}

fn http_server() -> std::net::SocketAddr {
    use std::io::Write;

    let server = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    let addr = server.local_addr().unwrap();
    std::thread::spawn(move || {
        for mut stream in server.incoming().flatten() {
            let mut buf = [0u8; 2048];
            let _ = stream.read(&mut buf);
            let _ = stream.write_all(
                b"HTTP/1.1 200 OK\r\nContent-Length: 9\r\nConnection: close\r\n\r\nupstream\n",
            );
        }
    });

    addr
}

#[test]
fn a_host_list_is_held_by_the_proxy_on_one_port() {
    use std::io::Write;
    use std::sync::Arc;

    if !sandbox_here() {
        return;
    }

    let scene = Scene::new("hosts");
    let upstream = http_server();
    let port = upstream.port();

    let listed = format!("http://radio.example.net:{port}");
    let targets = rox_plugins::hosts::parse_all(&[listed]).unwrap();
    let profile = Profile::plugin(&scene.package, &[], &scene.cache, &scene.data, &[], false)
        .through_proxy(targets.clone());

    let mut command = scene.command();
    command.env("UPSTREAM", port.to_string());
    let (mut process, pipes) = process::spawn_confined(
        "plugin",
        "seatbelt-probe",
        command,
        &scene.package,
        Extra::None,
        &profile,
    )
    .unwrap();

    let listener = process.take_listener().expect("rox bound a port for it");
    let at = std::net::TcpListener::from(listener.try_clone().unwrap())
        .local_addr()
        .unwrap();
    assert!(at.ip().is_loopback(), "{at}");

    let net = Arc::new(Stand {
        names: [
            (
                "radio.example.net".to_string(),
                "93.184.0.20".parse().unwrap(),
            ),
            (
                "other.example.net".to_string(),
                "93.184.0.21".parse().unwrap(),
            ),
        ]
        .into(),
        server: upstream,
    });
    let refusals = Arc::new(rox_plugins::hosts::Refusals::default());
    let proxy = rox_plugins::proxy::Proxy::serve(
        "plugin seatbelt-probe",
        listener,
        targets,
        net,
        refusals.clone(),
    )
    .unwrap();

    let mut out = String::new();
    let mut stdout = pipes.stdout;
    stdout.read_to_string(&mut out).unwrap();
    drop(pipes.stdin);
    process.wait_for(Duration::from_secs(20));
    let report = report(&out);

    assert_eq!(said(&report, "proxy_listed"), "ok", "{out}");
    assert_eq!(said(&report, "got"), "upstream", "{out}");
    assert_eq!(said(&report, "proxy_unlisted"), "refused", "{out}");
    assert_eq!(said(&report, "past_proxy"), "refused", "{out}");
    assert_eq!(said(&report, "connect"), "refused", "{out}");
    assert_eq!(said(&report, "read_outside"), "refused", "{out}");

    let refused: Vec<String> = refusals.list().into_iter().map(|r| r.target).collect();
    assert_eq!(refused, [format!("other.example.net:{port}")]);

    // The port is on this machine, so any program here can ask the proxy too. It gets what the
    // plugin gets: the listed hosts and nothing else.
    let ask = |host: &str| {
        let mut stream = std::net::TcpStream::connect(at).unwrap();
        stream
            .set_read_timeout(Some(Duration::from_secs(5)))
            .unwrap();
        write!(
            stream,
            "GET http://{host}:{port}/live HTTP/1.1\r\nHost: {host}:{port}\r\n\r\n"
        )
        .unwrap();

        let mut got = String::new();
        let _ = stream.read_to_string(&mut got);
        got
    };
    assert!(ask("radio.example.net").starts_with("HTTP/1.1 200"));
    assert!(ask("other.example.net").starts_with("HTTP/1.1 403"));

    proxy.stop();
}

const ARCHIVE: &str = "internet-archive";

/// The Internet Archive example behind its host list, started by the plugin host as rox starts
/// it. `list` swaps the hosts its manifest names.
fn archive_host(
    tmp: &Path,
    list: Option<&[&str]>,
    net: std::sync::Arc<dyn rox_plugins::proxy::Net>,
) -> Option<rox_plugins::Host> {
    use rox_plugins::{HostConfig, Kind, manifest};

    let source = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../examples/plugins")
        .join(ARCHIVE);
    let dir = tmp.join(ARCHIVE);
    std::fs::create_dir_all(&dir).unwrap();
    for name in ["archive.py", "icon.svg"] {
        std::fs::copy(source.join(name), dir.join(name)).unwrap();
    }

    let mut written: serde_json::Value =
        serde_json::from_str(&std::fs::read_to_string(source.join("plugin.json")).unwrap())
            .unwrap();
    if let Some(list) = list {
        written["capabilities"]["sandbox"]["network"] = serde_json::json!(list);
    }
    std::fs::write(dir.join("plugin.json"), written.to_string()).unwrap();

    let manifest = manifest::load(&dir, Kind::Plugin).expect("the copy's manifest loads");
    let command = match manifest::entry_for(&manifest, &dir) {
        Ok(command) => command,
        Err(e) => {
            eprintln!("skipping the Internet Archive example: {e}");
            return None;
        }
    };

    let hosts = manifest
        .capabilities
        .sandbox
        .as_ref()
        .map(|access| access.host_list().to_vec())
        .unwrap_or_default();
    assert!(!hosts.is_empty(), "the example lists its hosts");

    let interpreter =
        sandbox::interpreter_install(Path::new(command.get_program()), &dir, None, None);
    let (home, data) = (tmp.join("home"), tmp.join("data"));
    let profile = Profile::plugin(&dir, &interpreter, &home, &data, &[], false)
        .through_proxy(rox_plugins::hosts::parse_all(&hosts).unwrap());

    let mut config = HostConfig::new(dir, manifest, serde_json::json!({}), data);
    config.confine = Some(profile);
    config.net = net;

    Some(rox_plugins::Host::new(config))
}

fn search(host: &rox_plugins::Host) -> Result<serde_json::Value, String> {
    host.call(
        "source.search",
        serde_json::json!({"query": "ambient", "cursor": null}),
        host.timeouts().listing,
    )
}

/// A server that keeps the first bytes each caller sends and answers nothing.
fn listening_server() -> (
    std::net::SocketAddr,
    std::sync::Arc<std::sync::Mutex<Vec<Vec<u8>>>>,
) {
    let server = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    let addr = server.local_addr().unwrap();
    let heard = std::sync::Arc::new(std::sync::Mutex::new(Vec::new()));

    let keep = heard.clone();
    std::thread::spawn(move || {
        for mut stream in server.incoming().flatten() {
            let _ = stream.set_read_timeout(Some(Duration::from_secs(5)));
            let mut buf = [0u8; 16];
            let n = stream.read(&mut buf).unwrap_or(0);
            keep.lock().unwrap().push(buf[..n].to_vec());
        }
    });

    (addr, heard)
}

#[test]
fn the_plugin_host_puts_a_listed_plugin_behind_its_proxy() {
    if !sandbox_here() {
        return;
    }

    let tmp = tempfile::tempdir().unwrap();
    let tmp = tmp.path().canonicalize().unwrap();
    let (server, heard) = listening_server();
    let net = std::sync::Arc::new(Stand {
        names: [("archive.org".to_string(), "93.184.0.30".parse().unwrap())].into(),
        server,
    });

    // With its own list the plugin's HTTPS request leaves through the proxy and reaches the
    // stand-in, which isn't the Archive, so the search fails after the tunnel opened.
    let Some(host) = archive_host(&tmp.join("listed"), None, net.clone()) else {
        return;
    };
    host.ensure()
        .expect("hello answers from inside the sandbox");
    let answer = search(&host);

    assert!(answer.is_err(), "{answer:?}");
    let first = heard.lock().unwrap().first().cloned().unwrap_or_default();
    assert_eq!(first.first(), Some(&0x16), "a TLS hello: {first:?}");
    assert!(host.refused().is_empty(), "{:?}", host.refused());
    host.stop("test over");

    // With another list the same request is refused, and the host has it on record.
    let before = heard.lock().unwrap().len();
    let Some(host) = archive_host(&tmp.join("unlisted"), Some(&["example.org"]), net) else {
        return;
    };
    host.ensure()
        .expect("hello answers from inside the sandbox");
    let answer = search(&host);

    assert!(answer.is_err(), "{answer:?}");
    let refused: Vec<String> = host.refused().into_iter().map(|r| r.target).collect();
    assert_eq!(refused, ["archive.org:443"]);
    assert_eq!(heard.lock().unwrap().len(), before, "nothing was dialled");
    host.stop("test over");
}

struct ToStderr;

impl log::Log for ToStderr {
    fn enabled(&self, _: &log::Metadata) -> bool {
        true
    }

    fn log(&self, record: &log::Record) {
        eprintln!("[{}] {}", record.level(), record.args());
    }

    fn flush(&self) {}
}

/// Reaches archive.org for real, so it's run by hand:
/// `cargo test -p rox-plugins --test sandbox_macos -- --ignored --nocapture`.
#[test]
#[ignore = "reaches archive.org"]
fn the_archive_example_searches_over_https_through_the_proxy() {
    if !sandbox_here() {
        return;
    }
    let _ = log::set_logger(&ToStderr).map(|()| log::set_max_level(log::LevelFilter::Debug));

    let tmp = tempfile::tempdir().unwrap();
    let tmp = tmp.path().canonicalize().unwrap();
    let net = std::sync::Arc::new(rox_plugins::proxy::System);

    let host = archive_host(&tmp.join("listed"), None, net.clone()).expect("python3 is here");
    host.ensure()
        .expect("hello answers from inside the sandbox");
    let page = search(&host).expect("the Archive answers through the proxy");
    let entries = page["entries"].as_array().map(Vec::len).unwrap_or(0);
    eprintln!("the search came back with {entries} entries");
    assert!(entries > 0, "{page}");
    assert!(host.refused().is_empty(), "{:?}", host.refused());
    host.stop("test over");

    let host =
        archive_host(&tmp.join("unlisted"), Some(&["example.org"]), net).expect("python3 is here");
    host.ensure()
        .expect("hello answers from inside the sandbox");
    let answer = search(&host);
    eprintln!("with archive.org off its list: {answer:?}");
    assert!(answer.is_err());
    let refused: Vec<String> = host.refused().into_iter().map(|r| r.target).collect();
    assert_eq!(refused, ["archive.org:443"]);
    host.stop("test over");
}
