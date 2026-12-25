#![cfg(target_os = "linux")]

use std::collections::HashMap;
use std::io::Read;
use std::os::fd::AsFd;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::time::Duration;

use rox_plugins::process::{self, Extra};
use rox_plugins::sandbox::{self, Profile, Support};
use rox_plugins::{Kind, manifest};
use serde_json::json;

struct Scene {
    root: PathBuf,
    package: PathBuf,
    cache: PathBuf,
    library: PathBuf,
    _tcp: std::net::TcpListener,
    _udp: std::net::UdpSocket,
    _bus: std::os::unix::net::UnixListener,
    _abstract: std::os::unix::net::UnixListener,
}

impl Scene {
    fn new(tag: &str) -> Scene {
        use std::os::linux::net::SocketAddrExt;

        let root = std::env::temp_dir().join(format!("rox-sandbox-{tag}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);

        let dir = |rel: &str| {
            let path = root.join(rel);
            std::fs::create_dir_all(&path).unwrap();
            path
        };
        let file = |rel: &str, text: &str| {
            let path = root.join(rel);
            std::fs::write(&path, text).unwrap();
            path
        };

        let package = dir("data/plugins/sandbox-probe");
        let fixture = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/sandbox-probe");
        for name in ["renderer.json", "probe.py"] {
            std::fs::copy(fixture.join(name), package.join(name)).unwrap();
        }

        dir("home/.ssh");
        let home_file = file("home/.ssh/id_ed25519", "a key\n");
        let data_file = file("data/accounts.json", "{\"token\": \"secret\"}\n");
        let other = dir("data/plugins/someone-else");
        file("data/plugins/someone-else/plugin.json", "{}\n");
        let cache = dir("data/renderer-cache/sandbox-probe");
        let library = dir("music");
        let library_file = file("music/track.flac", "fLaC\n");
        dir("beside");
        let beside_file = file("beside/notes.txt", "not music\n");

        let tcp = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let udp = std::net::UdpSocket::bind("127.0.0.1:0").unwrap();
        let bus_path = root.join("bus");
        let bus = std::os::unix::net::UnixListener::bind(&bus_path).unwrap();
        let name = format!("rox-sandbox-{tag}-{}", std::process::id());
        let addr = std::os::unix::net::SocketAddr::from_abstract_name(name.as_bytes()).unwrap();
        let abstract_ = std::os::unix::net::UnixListener::bind_addr(&addr).unwrap();

        let wayland = std::env::var_os("XDG_RUNTIME_DIR")
            .zip(std::env::var_os("WAYLAND_DISPLAY"))
            .map(|(run, display)| Path::new(&run).join(display))
            .filter(|path| path.exists())
            .unwrap_or_else(|| bus_path.clone());

        let targets = json!({
            "home": root.join("home"),
            "home_file": home_file,
            "data_dir": root.join("data"),
            "data_file": data_file,
            "other_package": other,
            "tcp_port": tcp.local_addr().unwrap().port(),
            "udp_port": udp.local_addr().unwrap().port(),
            "bus": bus_path,
            "wayland": wayland,
            "abstract": name,
            "write_outside": root.join("home/planted"),
            "rox_pid": std::process::id(),
            "library_file": library_file,
            "beside_file": beside_file,
        });
        std::fs::write(package.join("targets.json"), targets.to_string()).unwrap();

        Scene {
            root,
            package,
            cache,
            library,
            _tcp: tcp,
            _udp: udp,
            _bus: bus,
            _abstract: abstract_,
        }
    }

    fn probe(&self, reads: &[PathBuf], network: bool) -> HashMap<String, String> {
        let manifest = manifest::load(&self.package, Kind::Renderer).unwrap();
        let command = manifest::entry_for(&manifest, &self.package).unwrap();
        let interpreter = self.install(Path::new(command.get_program()));

        self.probe_with(command, &interpreter, reads, network)
    }

    fn install(&self, program: &Path) -> Vec<PathBuf> {
        let home = self.root.join("home").canonicalize().unwrap();
        let data = self.root.join("data").canonicalize().unwrap();
        sandbox::interpreter_install(program, &self.package, Some(&home), Some(&data))
    }

    fn probe_with(
        &self,
        mut command: Command,
        interpreter: &[PathBuf],
        reads: &[PathBuf],
        network: bool,
    ) -> HashMap<String, String> {
        command.env("PROBE_OUT", "stdout").env("ROX_FRAMES_FD", "3");

        let frames_path = self.root.join("frames");
        std::fs::write(&frames_path, b"RXF1 frames").unwrap();
        let frames = std::fs::File::open(&frames_path).unwrap();

        let profile = Profile::renderer(&self.package, interpreter, &self.cache, reads, network);
        let abi = match sandbox::support() {
            Support::Sandbox { abi, .. } => abi,
            other => panic!("checked before: {other:?}"),
        };

        let (mut process, pipes) = process::spawn_confined(
            "renderer",
            "sandbox-probe",
            command,
            &self.package,
            Extra::Handles(vec![frames.as_fd()]),
            &profile,
            abi,
        )
        .unwrap();

        let mut out = String::new();
        let mut stdout = pipes.stdout;
        stdout.read_to_string(&mut out).unwrap();
        drop(pipes.stdin);
        process.wait_for(Duration::from_secs(10));

        eprintln!("{out}");
        assert!(
            out.contains("probe done"),
            "the probe ran to its end:\n{out}"
        );

        out.lines()
            .filter_map(|line| {
                let mut words = line.splitn(4, ' ');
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

fn runnable() -> bool {
    if !matches!(sandbox::support(), Support::Sandbox { .. }) {
        eprintln!("skipping the sandbox probe: {:?}", sandbox::support());
        return false;
    }
    if manifest::find_program("python3", None).is_none() {
        eprintln!("skipping the sandbox probe: no python3");
        return false;
    }

    true
}

fn assert_words(seen: &HashMap<String, String>, word: &str, names: &[&str]) {
    for name in names {
        assert_eq!(
            seen.get(*name).map(String::as_str),
            Some(word),
            "{name} should be {word}: {seen:?}"
        );
    }
}

const ALWAYS_BLOCKED: &[&str] = &[
    "home-file",
    "home-list",
    "data-dir-file",
    "data-dir-list",
    "other-package",
    "session-bus",
    "wayland",
    "abstract-unix",
    "write-package",
    "write-outside",
    "proc-environ",
    "proc-mem",
    "proc-cmdline",
    "ptrace-rox",
    "vm-read-rox",
    "proc-self",
    "dev-shm",
    "run-user",
    "etc-passwd",
    "tmp-list",
];

const ALWAYS_REACHED: &[&str] = &["own-folder", "own-list", "cache-write", "lent-fds"];

#[test]
fn a_renderer_reaches_its_own_things_and_nothing_else() {
    if !runnable() {
        return;
    }

    let scene = Scene::new("closed");
    let seen = scene.probe(&[], false);

    assert_words(&seen, "blocked", ALWAYS_BLOCKED);
    assert_words(&seen, "blocked", &["tcp-localhost", "udp-socket"]);
    assert_words(&seen, "reached", ALWAYS_REACHED);
    assert_words(&seen, "blocked", &["library-file", "beside-library"]);

    if !sandbox::Gaps::of_abi(abi()).signals {
        assert_words(&seen, "blocked", &["signal-rox-0", "signal-rox-cont"]);
    }

    assert_words(&seen, "reached", &["home-stat"]);
}

#[test]
fn the_network_ask_opens_tcp_and_udp_and_never_a_unix_socket() {
    if !runnable() {
        return;
    }

    let scene = Scene::new("network");
    let seen = scene.probe(&[], true);

    assert_words(&seen, "reached", &["tcp-localhost", "udp-socket"]);
    assert_words(&seen, "blocked", ALWAYS_BLOCKED);
    assert_words(&seen, "reached", ALWAYS_REACHED);
}

#[test]
fn a_read_ask_opens_that_folder_and_nothing_beside_it() {
    if !runnable() {
        return;
    }

    let scene = Scene::new("library");
    let seen = scene.probe(std::slice::from_ref(&scene.library), false);

    assert_words(&seen, "reached", &["library-file"]);
    assert_words(&seen, "blocked", &["beside-library", "tcp-localhost"]);
    assert_words(&seen, "blocked", ALWAYS_BLOCKED);
}

fn abi() -> u32 {
    match sandbox::support() {
        Support::Sandbox { abi, .. } => abi,
        _ => 0,
    }
}

#[test]
fn an_interpreter_under_home_reaches_its_install_and_nothing_beside_it() {
    if !runnable() {
        return;
    }

    let scene = Scene::new("pyenv");
    let versions = scene.root.join("home/.pyenv/versions");
    let install = versions.join("3.12.1");
    for dir in ["bin", "lib/python3.12"] {
        std::fs::create_dir_all(install.join(dir)).unwrap();
    }
    let python = manifest::find_program("python3", None).unwrap();
    let copied = install.join("bin/python3");
    std::fs::copy(python.canonicalize().unwrap(), &copied).unwrap();
    let inside = install.join("lib/python3.12/marker.txt");
    std::fs::write(&inside, "in the install\n").unwrap();
    let beside = versions.join("notes.txt");
    std::fs::write(&beside, "beside the install\n").unwrap();

    let targets_at = scene.package.join("targets.json");
    let mut targets: serde_json::Value =
        serde_json::from_str(&std::fs::read_to_string(&targets_at).unwrap()).unwrap();
    targets["install_file"] = json!(inside);
    targets["beside_install"] = json!(beside);
    std::fs::write(&targets_at, targets.to_string()).unwrap();

    let install = install.canonicalize().unwrap();
    let interpreter = scene.install(&copied);
    assert_eq!(interpreter, [install.join("bin"), install.join("lib")]);

    let mut command = Command::new(&copied);
    command.arg(scene.package.join("probe.py"));
    let seen = scene.probe_with(command, &interpreter, &[], false);

    assert_words(&seen, "reached", &["install-file"]);
    assert_words(&seen, "blocked", &["beside-install"]);
    assert_words(&seen, "blocked", ALWAYS_BLOCKED);
    assert_words(&seen, "reached", ALWAYS_REACHED);

    let mut command = Command::new(&copied);
    command.arg(scene.package.join("probe.py"));
    let profile = Profile::renderer(&scene.package, &[], &scene.cache, &[], false);
    let refused = process::spawn_confined(
        "renderer",
        "pyenv",
        command,
        &scene.package,
        Extra::None,
        &profile,
        abi(),
    );
    assert!(refused.is_err(), "it ran without its install granted");
}

#[test]
fn a_declared_program_under_home_runs_and_an_undeclared_one_doesnt() {
    if !runnable() {
        return;
    }

    let scene = Scene::new("declared");
    let bin = scene.root.join("home/.tool/bin");
    std::fs::create_dir_all(&bin).unwrap();
    let python = manifest::find_program("python3", None).unwrap();
    let tool = bin.join("rox-test-tool");
    std::fs::copy(python.canonicalize().unwrap(), &tool).unwrap();

    let home = scene.root.join("home").canonicalize().unwrap();
    let data = scene.root.join("data").canonicalize().unwrap();
    let declared = sandbox::program_installs(
        std::slice::from_ref(&tool),
        &scene.package,
        Some(&home),
        Some(&data),
    );
    assert_eq!(
        declared,
        [tool.canonicalize().unwrap()],
        "its own file alone"
    );

    let run = |grants: &[PathBuf]| -> String {
        let mut command = Command::new("sh");
        command.arg("-c").arg(format!(
            "\"{}\" -c 'print(\"tool ran\")' 2>&1; echo done",
            tool.display()
        ));
        let profile = Profile::renderer(&scene.package, grants, &scene.cache, &[], false);

        let (mut process, pipes) = process::spawn_confined(
            "renderer",
            "declared",
            command,
            &scene.package,
            Extra::None,
            &profile,
            abi(),
        )
        .unwrap();

        let mut out = String::new();
        let mut stdout = pipes.stdout;
        stdout.read_to_string(&mut out).unwrap();
        process.wait_for(Duration::from_secs(10));
        out
    };

    let granted = run(&declared);
    assert!(granted.contains("tool ran"), "{granted}");

    let refused = run(&[]);
    assert!(
        refused.contains("done"),
        "the script ran to its end: {refused}"
    );
    assert!(!refused.contains("tool ran"), "{refused}");
}

#[test]
fn a_shell_runs_confined() {
    if !matches!(sandbox::support(), Support::Sandbox { .. }) {
        return;
    }

    let scene = Scene::new("shell");
    let mut command = Command::new("sh");
    command
        .arg("-c")
        .arg("echo ran > \"$ROX_CACHE_DIR/ran\"; cat \"$ROX_CACHE_DIR/ran\"");
    let profile = Profile::renderer(&scene.package, &[], &scene.cache, &[], false);

    let (mut process, pipes) = process::spawn_confined(
        "renderer",
        "shell",
        command,
        &scene.package,
        Extra::None,
        &profile,
        abi(),
    )
    .unwrap();

    let mut out = String::new();
    let mut stdout = pipes.stdout;
    stdout.read_to_string(&mut out).unwrap();
    process.wait_for(Duration::from_secs(5));

    assert_eq!(out, "ran\n");
}

// ── The Nix store ──

/// What a confined program prints, and what it ends with on stderr.
fn says(scene: &Scene, command: Command, store: sandbox::Store) -> (String, Vec<String>) {
    let program = PathBuf::from(command.get_program());
    let (home, data) = scene.plugin_folders();
    let profile = Profile::plugin(
        &scene.package,
        &scene.install(&program),
        &home,
        &data,
        &[],
        false,
    )
    .with_store(store);

    let (mut process, pipes) = process::spawn_confined(
        "plugin",
        "store",
        command,
        &scene.package,
        Extra::None,
        &profile,
        abi(),
    )
    .unwrap();

    let mut out = String::new();
    let mut stdout = pipes.stdout;
    stdout.read_to_string(&mut out).unwrap();
    process.wait_for(Duration::from_secs(10));

    (out, process.last_words(Duration::from_secs(2)))
}

/// A dotfile of this user's that Home Manager links into the store, where there is one.
fn dotfile() -> Option<PathBuf> {
    let home = std::env::home_dir()?;

    [home.clone(), home.join(".config")]
        .iter()
        .filter_map(|dir| std::fs::read_dir(dir).ok())
        .flatten()
        .flatten()
        .map(|entry| entry.path())
        .find(|path| {
            std::fs::read_link(path)
                .is_ok_and(|to| to.to_string_lossy().contains("-home-manager-files/"))
                && path.is_file()
        })
}

#[test]
fn a_plugin_reads_no_dotfile_through_the_nix_store_and_cant_list_it() {
    if !runnable() || !Path::new("/nix/store").is_dir() {
        return;
    }

    let scene = Scene::new("store");
    let script = "import os, sys\n\
        def attempt(name, what):\n\
        \x20   try: what(); print(name, 'open')\n\
        \x20   except PermissionError: print(name, 'refused')\n\
        attempt('list', lambda: os.listdir('/nix/store'))\n\
        for path in sys.argv[1:]: attempt('dotfile', lambda: open(path).read())\n";
    let dotfile = dotfile();
    let ask = |store| {
        let mut command = Command::new(manifest::find_program("python3", None).unwrap());
        command.args(["-c", script]).args(&dotfile);
        says(&scene, command, store).0
    };

    let (kept, open) = match dotfile {
        Some(_) => (
            "list refused\ndotfile refused\n",
            "list open\ndotfile open\n",
        ),
        None => ("list refused\n", "list open\n"),
    };
    assert_eq!(ask(sandbox::Store::default()), kept);
    assert_eq!(ask(sandbox::Store::Whole), open, "what the card warns of");
}

#[test]
fn a_confined_python_still_starts_the_systems_programs() {
    if !runnable() || manifest::find_program("git", None).is_none() {
        return;
    }

    let scene = Scene::new("system-programs");
    let script = "import os, subprocess\n\
        repo = os.environ['HOME'] + '/repo'\n\
        run = lambda *args: subprocess.run(args, check=True, capture_output=True, text=True).stdout\n\
        run('git', 'init', '-q', repo)\n\
        print(run('ls', '-A', repo).strip())\n\
        print(run('git', '-C', repo, 'status', '--porcelain') == '')\n";
    let mut command = Command::new(manifest::find_program("python3", None).unwrap());
    command.args(["-c", script]);
    // Git quits over an /etc/gitconfig it can't read, and the sandbox gives it none.
    command.env("GIT_CONFIG_NOSYSTEM", "1");

    let (out, said) = says(&scene, command, sandbox::Store::default());
    assert_eq!(out, ".git\nTrue\n", "{said:?}");
}

#[test]
fn a_store_path_a_program_isnt_given_is_said_in_its_last_words() {
    if !runnable() {
        return;
    }

    let scene = Scene::new("store-hint");
    let refused = "/nix/store/00000000000000000000000000000000-gone/lib/libgone.so";
    let mut command = Command::new("sh");
    command.args([
        "-c",
        &format!("echo '{refused}: cannot open shared object file' >&2"),
    ]);

    let (_, said) = says(&scene, command, sandbox::Store::default());
    assert_eq!(said.len(), 2, "{said:?}");
    assert!(
        said[1].contains("store paths installed programs"),
        "{said:?}"
    );
}

#[test]
#[ignore]
fn what_starting_confined_costs() {
    if !runnable() {
        return;
    }

    let scene = Scene::new("cost");
    let python = manifest::find_program("python3", None).unwrap();
    let programs: [(&str, PathBuf, &[&str]); 2] = [
        ("sh -c true", PathBuf::from("/bin/sh"), &["-c", "true"]),
        ("python3 -c pass", python, &["-c", "pass"]),
    ];

    for (name, program, args) in programs {
        let time = |confined: bool| {
            let mut runs: Vec<Duration> = (0..30)
                .map(|_| {
                    let mut command = Command::new(&program);
                    command.args(args);
                    let began = std::time::Instant::now();

                    let (mut process, pipes) = match confined {
                        true => {
                            let profile = Profile::renderer(
                                &scene.package,
                                &scene.install(&program),
                                &scene.cache,
                                &[],
                                false,
                            );
                            process::spawn_confined(
                                "renderer",
                                "cost",
                                command,
                                &scene.package,
                                Extra::None,
                                &profile,
                                abi(),
                            )
                        }
                        false => process::spawn_with(
                            "renderer",
                            "cost",
                            command,
                            &scene.package,
                            Extra::None,
                        ),
                    }
                    .unwrap();

                    let mut out = Vec::new();
                    let mut stdout = pipes.stdout;
                    stdout.read_to_end(&mut out).unwrap();
                    let took = began.elapsed();
                    process.wait_for(Duration::from_secs(10));

                    took
                })
                .collect();
            let first = runs[0];
            runs.sort();
            (first, runs[runs.len() / 2])
        };

        let (open, closed) = (time(false), time(true));
        eprintln!("{name}: unconfined {open:?}, confined {closed:?}");
    }
}

// ── Plugins ──

impl Scene {
    fn plugin_folders(&self) -> (PathBuf, PathBuf) {
        let home = self.root.join("data/plugin-home/sandbox-probe");
        let data = self.root.join("data/plugin-data/sandbox-probe");
        std::fs::create_dir_all(&data).unwrap();

        (home, data)
    }

    fn plugin_probe(&self, network: bool) -> HashMap<String, String> {
        let (home, data) = self.plugin_folders();

        let targets_at = self.package.join("targets.json");
        let mut targets: serde_json::Value =
            serde_json::from_str(&std::fs::read_to_string(&targets_at).unwrap()).unwrap();
        targets["plugin_data"] = json!(data);
        targets["resolve"] = json!(network);
        std::fs::write(&targets_at, targets.to_string()).unwrap();

        let manifest = manifest::load(&self.package, Kind::Renderer).unwrap();
        let mut command = manifest::entry_for(&manifest, &self.package).unwrap();
        command.env("PROBE_OUT", "stdout");
        let interpreter = self.install(Path::new(command.get_program()));
        let profile = Profile::plugin(&self.package, &interpreter, &home, &data, &[], network);

        let (mut process, pipes) = process::spawn_confined(
            "plugin",
            "sandbox-probe",
            command,
            &self.package,
            Extra::None,
            &profile,
            abi(),
        )
        .unwrap();

        let mut out = String::new();
        let mut stdout = pipes.stdout;
        stdout.read_to_string(&mut out).unwrap();
        drop(pipes.stdin);
        process.wait_for(Duration::from_secs(10));

        eprintln!("{out}");
        assert!(
            out.contains("probe done"),
            "the probe ran to its end:\n{out}"
        );

        out.lines()
            .filter_map(|line| {
                let mut words = line.splitn(4, ' ');
                (words.next()? == "probe").then_some(())?;
                Some((words.next()?.to_string(), words.next()?.to_string()))
            })
            .collect()
    }
}

const PLUGIN_REACHED: &[&str] = &["own-folder", "own-list", "cache-write", "plugin-data"];

#[test]
fn a_sandboxed_plugin_writes_its_data_folder_and_reads_nothing_of_the_users() {
    if !runnable() {
        return;
    }

    let scene = Scene::new("plugin-closed");
    let seen = scene.plugin_probe(false);

    assert_words(&seen, "reached", PLUGIN_REACHED);
    assert_words(&seen, "blocked", ALWAYS_BLOCKED);
    assert_words(&seen, "blocked", &["tcp-localhost", "udp-socket"]);
    assert!(!seen.contains_key("resolve-localhost"), "{seen:?}");
}

#[test]
fn a_plugin_that_asks_for_the_network_reaches_it_and_nothing_else_more() {
    if !runnable() {
        return;
    }

    let scene = Scene::new("plugin-network");
    let seen = scene.plugin_probe(true);

    assert_words(
        &seen,
        "reached",
        &["tcp-localhost", "udp-socket", "resolve-localhost"],
    );
    assert_words(&seen, "reached", PLUGIN_REACHED);
    assert_words(&seen, "blocked", ALWAYS_BLOCKED);
}

#[test]
fn a_plugins_undeclared_helper_outside_the_system_folders_is_refused() {
    if !runnable() {
        return;
    }

    let scene = Scene::new("plugin-helper");
    let (home, data) = scene.plugin_folders();
    let bin = scene.root.join("home/.tool/bin");
    std::fs::create_dir_all(&bin).unwrap();
    let python = manifest::find_program("python3", None).unwrap();
    let tool = bin.join("rox-test-helper");
    std::fs::copy(python.canonicalize().unwrap(), &tool).unwrap();

    let run = |grants: &[PathBuf]| -> String {
        let mut command = Command::new("sh");
        command.arg("-c").arg(format!(
            "\"{}\" -c 'print(\"helper ran\")' 2>&1; echo done",
            tool.display()
        ));
        let profile = Profile::plugin(&scene.package, grants, &home, &data, &[], true);

        let (mut process, pipes) = process::spawn_confined(
            "plugin",
            "helper",
            command,
            &scene.package,
            Extra::None,
            &profile,
            abi(),
        )
        .unwrap();

        let mut out = String::new();
        let mut stdout = pipes.stdout;
        stdout.read_to_string(&mut out).unwrap();
        process.wait_for(Duration::from_secs(10));
        out
    };

    let refused = run(&[]);
    assert!(
        refused.contains("done"),
        "the script ran to its end: {refused}"
    );
    assert!(!refused.contains("helper ran"), "{refused}");

    let declared = scene.install(&tool);
    assert!(run(&declared).contains("helper ran"));
}

#[test]
fn a_sandboxed_host_runs_the_tones_example() {
    use rox_plugins::{Host, HostConfig};

    if !runnable() {
        return;
    }

    let scene = Scene::new("plugin-tones");
    let (home, data) = scene.plugin_folders();
    let tones = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../examples/plugins/tones");
    let manifest = manifest::load(&tones, Kind::Plugin).unwrap();
    assert!(
        manifest.capabilities.sandbox.is_some(),
        "the example asks for the sandbox"
    );

    let command = manifest::entry_for(&manifest, &tones).unwrap();
    let interpreter = scene.install(Path::new(command.get_program()));
    let profile = Profile::plugin(&tones, &interpreter, &home, &data, &[], false);

    let mut config = HostConfig::new(tones.clone(), manifest, json!({}), data.clone());
    config.confine = Some((profile, abi()));
    let host = Host::new(config);

    let call = |method: &'static str, params: serde_json::Value| {
        host.call(method, params, host.timeouts().listing)
            .unwrap_or_else(|e| panic!("{method}: {e}"))
    };

    let roots = call("source.browse", json!({ "node": null, "cursor": null }));
    assert_eq!(roots["entries"][0]["node"]["id"], "tones", "{roots}");

    let opened = call("source.open", json!({ "key": "tone:A3" }));
    let read = call(
        "source.read",
        json!({ "stream": opened["stream"], "offset": 0, "len": 16 }),
    );
    assert!(
        read["data"].as_str().is_some_and(|d| !d.is_empty()),
        "{read}"
    );

    let job = call(
        "source.action",
        json!({ "action": "export", "items": ["tone:A3"], "params": { "seconds": 1 } }),
    );
    let exported = data.join("exports/tone A3.wav");
    let deadline = std::time::Instant::now() + Duration::from_secs(10);
    while !exported.is_file() && std::time::Instant::now() < deadline {
        std::thread::sleep(Duration::from_millis(50));
    }
    assert!(exported.is_file(), "{job}: nothing in {}", data.display());

    host.stop("test over");
}

// ── A plugin's host list ──

struct Stand {
    names: HashMap<String, Vec<std::net::IpAddr>>,
    server: std::net::SocketAddr,
}

impl rox_plugins::proxy::Net for Stand {
    fn resolve(&self, host: &str, _port: u16) -> std::io::Result<Vec<std::net::IpAddr>> {
        self.names
            .get(host)
            .cloned()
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

fn served() -> std::net::SocketAddr {
    use std::io::Write;

    let server = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    let at = server.local_addr().unwrap();
    std::thread::spawn(move || {
        for mut stream in server.incoming().flatten() {
            let mut got = Vec::new();
            let mut buf = [0u8; 1024];
            while !got.windows(4).any(|w| w == b"\r\n\r\n") {
                match stream.read(&mut buf) {
                    Ok(0) | Err(_) => break,
                    Ok(n) => got.extend_from_slice(&buf[..n]),
                }
            }
            let _ = stream.write_all(
                b"HTTP/1.1 200 OK\r\nContent-Length: 6\r\nConnection: close\r\n\r\nserved",
            );
        }
    });
    at
}

fn stand() -> Stand {
    let public = |text: &str| vec![text.parse().unwrap()];
    Stand {
        names: [
            ("api.example.org", public("93.184.0.10")),
            ("n1.cdn.example.org", public("93.184.0.11")),
            ("radio.example.net", public("93.184.0.12")),
            ("elsewhere.example.net", public("93.184.0.13")),
            ("sneaky.example.org", public("192.168.77.7")),
        ]
        .into_iter()
        .map(|(name, ips)| (name.to_string(), ips))
        .collect(),
        server: served(),
    }
}

fn listed() -> Vec<rox_plugins::hosts::Target> {
    let list: Vec<String> = [
        "api.example.org",
        "*.cdn.example.org",
        "sneaky.example.org",
        "http://radio.example.net:8000",
    ]
    .into_iter()
    .map(String::from)
    .collect();
    rox_plugins::hosts::parse_all(&list).unwrap()
}

fn host_list_probe(scene: &Scene) -> (HashMap<String, String>, Vec<String>, PathBuf) {
    use std::io::{BufRead, BufReader};
    use std::sync::Arc;

    let (home, data) = scene.plugin_folders();
    let targets_at = scene.package.join("targets.json");
    let mut targets: serde_json::Value =
        serde_json::from_str(&std::fs::read_to_string(&targets_at).unwrap()).unwrap();
    targets["plugin_data"] = json!(data);
    targets["hold"] = json!(true);
    targets["proxy"] = json!({
        "declared": "api.example.org",
        "wildcard": "n1.cdn.example.org",
        "plain_url": "http://radio.example.net:8000/live",
        "undeclared": "elsewhere.example.net",
        "private": "sneaky.example.org",
        "public_ip": "93.184.0.10",
    });
    std::fs::write(&targets_at, targets.to_string()).unwrap();

    let manifest = manifest::load(&scene.package, Kind::Renderer).unwrap();
    let mut command = manifest::entry_for(&manifest, &scene.package).unwrap();
    command.env("PROBE_OUT", "stdout");
    let interpreter = scene.install(Path::new(command.get_program()));
    let profile = Profile::plugin(&scene.package, &interpreter, &home, &data, &[], false)
        .through_proxy(listed());

    let (mut process, pipes) = process::spawn_confined(
        "plugin",
        "sandbox-probe",
        command,
        &scene.package,
        Extra::None,
        &profile,
        abi(),
    )
    .unwrap();

    let refusals = Arc::new(rox_plugins::hosts::Refusals::default());
    let proxy = rox_plugins::proxy::Proxy::serve(
        "plugin sandbox-probe",
        process
            .take_listener()
            .expect("a host list's child listens"),
        profile.hosts.clone(),
        Arc::new(stand()),
        refusals.clone(),
    )
    .unwrap();

    let mut out = String::new();
    let mut lines = BufReader::new(pipes.stdout);
    let mut line = String::new();
    while lines.read_line(&mut line).unwrap_or(0) > 0 {
        out.push_str(&line);
        if line.starts_with("probe done") {
            break;
        }
        line.clear();
    }

    let namespace = std::fs::read_link(format!("/proc/{}/ns/net", process.pid())).unwrap();
    drop(pipes.stdin);
    process.wait_for(Duration::from_secs(10));
    drop(proxy);

    eprintln!("{out}");
    assert!(
        out.contains("probe done"),
        "the probe ran to its end:\n{out}"
    );

    let seen = out
        .lines()
        .filter_map(|line| {
            let mut words = line.splitn(4, ' ');
            (words.next()? == "probe").then_some(())?;
            Some((words.next()?.to_string(), words.next()?.to_string()))
        })
        .collect();
    let refused = refusals.list().into_iter().map(|r| r.target).collect();

    (seen, refused, namespace)
}

#[test]
fn a_host_list_reaches_its_hosts_through_the_proxy_and_nothing_else() {
    if !runnable() {
        return;
    }
    if matches!(sandbox::support(), Support::Sandbox { gaps, .. } if gaps.hosts) {
        eprintln!("skipping the host list probe: no network namespace for a plugin here");
        return;
    }

    let scene = Scene::new("plugin-hosts");
    let (seen, refused, namespace) = host_list_probe(&scene);

    assert_words(
        &seen,
        "reached",
        &[
            "proxy-env",
            "proxy-declared",
            "proxy-wildcard",
            "proxy-tunnel-client",
            "proxy-plain",
        ],
    );
    assert_words(
        &seen,
        "blocked",
        &[
            "proxy-undeclared",
            "proxy-other-port",
            "proxy-private",
            "direct-public",
            "direct-dns",
            "direct-loopback",
            "tcp-localhost",
        ],
    );
    assert_words(&seen, "reached", PLUGIN_REACHED);

    scene._udp.set_nonblocking(true).unwrap();
    let mut buf = [0u8; 16];
    assert!(
        scene._udp.recv(&mut buf).is_err(),
        "a datagram reached loopback outside the plugin's namespace"
    );
    assert_words(&seen, "blocked", ALWAYS_BLOCKED);

    assert_eq!(
        refused,
        [
            "elsewhere.example.net:443",
            "api.example.org:8443",
            "sneaky.example.org:443",
        ]
    );

    let ours = std::fs::read_link("/proc/self/ns/net").unwrap();
    assert_ne!(
        namespace, ours,
        "the probe ran in a network namespace of its own"
    );
    let outside = std::net::TcpStream::connect(("127.0.0.1", rox_plugins::proxy::PORT));
    assert!(
        outside.is_err(),
        "the proxy's port answered outside the plugin's namespace"
    );
}

#[test]
fn a_plugins_proxy_goes_when_the_plugin_does() {
    use rox_plugins::{Host, HostConfig};
    use std::sync::Arc;

    if !runnable() {
        return;
    }
    if matches!(sandbox::support(), Support::Sandbox { gaps, .. } if gaps.hosts) {
        return;
    }

    let scene = Scene::new("plugin-hosts-life");
    let (home, data) = scene.plugin_folders();
    let plugin = scene.root.join("data/plugins/hp");
    std::fs::create_dir_all(&plugin).unwrap();
    std::fs::write(
        plugin.join("plugin.json"),
        json!({
            "id": "hp", "name": "HP", "version": "1", "api": 1,
            "entry": { "script": { "path": "hp.py", "interpreter": "python3" } },
            "capabilities": { "source": { "label": "HP" }, "sandbox": { "network": ["api.example.org"] } }
        })
        .to_string(),
    )
    .unwrap();
    std::fs::write(
        plugin.join("hp.py"),
        "import json, sys\n\
         for line in sys.stdin:\n\
         \x20   req = json.loads(line)\n\
         \x20   out = {'name': 'HP', 'version': '1', 'api': 1} if req['method'] == 'hello' else None\n\
         \x20   print(json.dumps({'jsonrpc': '2.0', 'id': req['id'], 'result': out}), flush=True)\n",
    )
    .unwrap();

    let manifest = manifest::load(&plugin, Kind::Plugin).unwrap();
    let command = manifest::entry_for(&manifest, &plugin).unwrap();
    let interpreter = scene.install(Path::new(command.get_program()));
    let profile =
        Profile::plugin(&plugin, &interpreter, &home, &data, &[], false).through_proxy(listed());

    let mut config = HostConfig::new(plugin.clone(), manifest, json!({}), data.clone());
    config.confine = Some((profile, abi()));
    config.net = Arc::new(stand());
    let host = Host::new(config);
    host.ensure().unwrap();

    let proxy_threads = || {
        std::fs::read_dir("/proc/self/task")
            .unwrap()
            .flatten()
            .filter(|task| {
                std::fs::read_to_string(task.path().join("comm"))
                    .is_ok_and(|name| name.starts_with("plugin hp-"))
            })
            .count()
    };
    assert!(proxy_threads() > 0, "the proxy runs while the plugin does");

    let pid = host.pid().unwrap();
    // SAFETY: a signal to the plugin this test started.
    unsafe { libc_kill(pid as i32) };

    let deadline = std::time::Instant::now() + Duration::from_secs(10);
    while proxy_threads() > 0 && std::time::Instant::now() < deadline {
        std::thread::sleep(Duration::from_millis(20));
    }
    assert_eq!(proxy_threads(), 0, "the proxy outlived its plugin");

    host.stop("test over");
}

unsafe extern "C" {
    fn kill(pid: i32, sig: i32) -> i32;
}

unsafe fn libc_kill(pid: i32) {
    // SAFETY: the caller's.
    unsafe {
        kill(pid, 9);
    }
}
