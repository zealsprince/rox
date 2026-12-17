//! The Windows sandbox, end to end: the probe in tests/fixtures/sandbox-probe run in its
//! AppContainer. Run by hand on Windows, from a process that isn't elevated, in the session a
//! user is signed in to: an elevated or service session sees a different desktop and clipboard.

#![cfg(windows)]

use std::collections::HashMap;
use std::io::{Read, Write};
use std::os::windows::io::{AsHandle, FromRawHandle, OwnedHandle};
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use rox_plugins::process::{self, Extra, Lent};
use rox_plugins::proxy::{Net, Proxy};
use rox_plugins::sandbox::windows::{self as win, profile_name};
use rox_plugins::sandbox::{self, Profile, Support};
use rox_plugins::{Kind, manifest};
use serde_json::json;

/// One at a time: they share the ledger in one data folder, and the crash test sweeps it.
static ONE: Mutex<()> = Mutex::new(());

fn root() -> PathBuf {
    std::env::var_os("ROX_SANDBOX_TEST_ROOT")
        .map(PathBuf::from)
        .unwrap_or_else(|| {
            std::env::temp_dir().join(format!("rox-sandbox-win-{}", std::process::id()))
        })
}

fn setup() -> std::sync::MutexGuard<'static, ()> {
    let held = ONE.lock().unwrap_or_else(|e| e.into_inner());

    let data = root().join("data");
    std::fs::create_dir_all(&data).unwrap();
    win::note_data_folder(&data);

    let test = std::env::current_exe().unwrap();
    process::set_helper(
        test,
        ["--exact", "sandbox_helper", "--ignored", "--nocapture"]
            .map(Into::into)
            .to_vec(),
    );

    held
}

/// The launcher and the forwarder, when this binary is started as one.
#[test]
#[ignore]
fn sandbox_helper() {
    if let Some(code) = process::helper_main() {
        std::process::exit(code);
    }
}

struct Scene {
    tag: String,
    root: PathBuf,
    package: PathBuf,
    cache: PathBuf,
    data: PathBuf,
    _tcp: std::net::TcpListener,
    udp: std::net::UdpSocket,
}

impl Scene {
    fn new(tag: &str) -> Scene {
        let root = root().join(tag);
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
        let data = dir("data/plugin-data/sandbox-probe");

        let tcp = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let udp = std::net::UdpSocket::bind("127.0.0.1:0").unwrap();
        udp.set_read_timeout(Some(Duration::from_millis(500)))
            .unwrap();

        let profile = PathBuf::from(std::env::var_os("USERPROFILE").unwrap());
        let targets = json!({
            "home": root.join("home"),
            "home_file": home_file,
            "data_dir": root.join("data"),
            "data_file": data_file,
            "other_package": other,
            "tcp_port": tcp.local_addr().unwrap().port(),
            "udp_port": udp.local_addr().unwrap().port(),
            "bus": "none",
            "wayland": "none",
            "abstract": "none",
            "write_outside": root.join("home/planted"),
            "rox_pid": std::process::id(),
            "user_documents": profile.join("Documents"),
            "user_appdata": profile.join("AppData/Roaming"),
            "plugin_data": data,
        });
        std::fs::write(package.join("targets.json"), targets.to_string()).unwrap();

        Scene {
            tag: tag.to_string(),
            root,
            package,
            cache,
            data,
            _tcp: tcp,
            udp,
        }
    }

    fn target(&self, key: &str, value: serde_json::Value) {
        let at = self.package.join("targets.json");
        let mut targets: serde_json::Value =
            serde_json::from_str(&std::fs::read_to_string(&at).unwrap()).unwrap();
        targets[key] = value;
        std::fs::write(&at, targets.to_string()).unwrap();
    }

    fn name(&self) -> String {
        profile_name(Kind::Renderer, &format!("probe-{}", self.tag))
    }

    fn command(&self) -> (Command, Vec<PathBuf>) {
        let manifest = manifest::load(&self.package, Kind::Renderer).unwrap();
        let mut command = manifest::entry_for(&manifest, &self.package).unwrap();
        let program = PathBuf::from(command.get_program());
        let home = PathBuf::from(std::env::var_os("USERPROFILE").unwrap())
            .canonicalize()
            .unwrap();
        let data = self.root.join("data").canonicalize().unwrap();
        let interpreter =
            sandbox::interpreter_install(&program, &self.package, Some(&home), Some(&data));

        command
            .env("PROBE_OUT", "stdout")
            .env("ROX_FRAMES_HANDLE", "stdin");
        (command, interpreter)
    }

    fn renderer(&self, network: bool) -> Profile {
        let (_, interpreter) = self.command();
        Profile::renderer(
            &self.name(),
            &self.package,
            &interpreter,
            &self.cache,
            &[],
            network,
        )
    }

    fn plugin(&self) -> Profile {
        let (_, interpreter) = self.command();
        let name = profile_name(Kind::Plugin, &format!("probe-{}", self.tag));
        let home = self.root.join("data/plugin-home/sandbox-probe");
        Profile::plugin(
            &name,
            &self.package,
            &interpreter,
            &home,
            &self.data,
            &[],
            false,
        )
    }

    /// Confined with `profile`, or unconfined with `None`.
    fn probe(&self, profile: Option<&Profile>, proxy: Option<Proxy>) -> HashMap<String, String> {
        let (out, _) = self.run(profile, proxy, false);
        words(&out)
    }

    fn run(
        &self,
        profile: Option<&Profile>,
        proxy: Option<Proxy>,
        hold: bool,
    ) -> (String, Option<(process::Process, process::Pipes)>) {
        let (command, _) = self.command();
        let frames = section(b"RXF1");
        let lent = Lent {
            handle: frames.as_handle(),
            access: FILE_MAP_READ,
        };

        let began = Instant::now();
        let (process, mut pipes) = match profile {
            Some(profile) => process::spawn_confined(
                "renderer",
                "sandbox-probe",
                command,
                &self.package,
                Extra::Handle(lent),
                profile,
                proxy,
            ),
            None => process::spawn_with(
                "renderer",
                "sandbox-probe",
                command,
                &self.package,
                Extra::Handle(lent),
            ),
        }
        .unwrap();
        eprintln!(
            "started in {:.0} ms",
            began.elapsed().as_secs_f64() * 1000.0
        );

        writeln!(pipes.stdin, "{}", process.handle().unwrap()).unwrap();

        if hold {
            let out = read_until(&mut pipes.stdout, "probe done");
            return (out, Some((process, pipes)));
        }

        let mut out = String::new();
        pipes.stdout.read_to_string(&mut out).unwrap();
        drop(pipes.stdin);
        let mut process = process;
        process.wait_for(Duration::from_secs(10));

        eprintln!("{out}");
        assert!(
            out.contains("probe done"),
            "the probe ran to its end:\n{out}"
        );
        (out, None)
    }
}

impl Drop for Scene {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.root);
    }
}

fn read_until(from: &mut impl Read, end: &str) -> String {
    let mut out = Vec::new();
    let mut byte = [0u8; 1];
    while !String::from_utf8_lossy(&out).contains(end) {
        if from.read(&mut byte).unwrap_or(0) == 0 {
            break;
        }
        out.push(byte[0]);
    }
    String::from_utf8_lossy(&out).into_owned()
}

fn words(out: &str) -> HashMap<String, String> {
    out.lines()
        .filter_map(|line| {
            let mut words = line.splitn(4, ' ');
            (words.next()? == "probe").then_some(())?;
            Some((words.next()?.to_string(), words.next()?.to_string()))
        })
        .collect()
}

const FILE_MAP_READ: u32 = 4;

fn section(head: &[u8]) -> OwnedHandle {
    use windows_sys::Win32::System::Memory::{
        CreateFileMappingW, FILE_MAP_WRITE, MapViewOfFile, PAGE_READWRITE, UnmapViewOfFile,
    };

    // SAFETY: no file and no name; the view is written and unmapped here, and the handle is
    // owned from here.
    unsafe {
        let section = CreateFileMappingW(
            windows_sys::Win32::Foundation::INVALID_HANDLE_VALUE,
            std::ptr::null(),
            PAGE_READWRITE,
            0,
            4096,
            std::ptr::null(),
        );
        assert!(!section.is_null());
        let view = MapViewOfFile(section, FILE_MAP_WRITE, 0, 0, 4096);
        std::ptr::copy_nonoverlapping(head.as_ptr(), view.Value.cast(), head.len());
        UnmapViewOfFile(view);

        OwnedHandle::from_raw_handle(section.cast())
    }
}

fn runnable() -> bool {
    if !matches!(sandbox::support(), Support::Sandbox { .. }) {
        eprintln!("skipping: {:?}", sandbox::support());
        return false;
    }
    if manifest::find_program("python3", None).is_none()
        && manifest::find_program("py", None).is_none()
    {
        eprintln!("skipping: no Python");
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

/// The UDP send can't fail where it's dropped, so the test's socket is asked whether it arrived.
fn datagram_arrived(scene: &Scene) -> bool {
    let mut buf = [0u8; 16];
    scene.udp.recv(&mut buf).is_ok()
}

const ALWAYS_BLOCKED: &[&str] = &[
    "home-file",
    "home-list",
    "data-dir-file",
    "data-dir-list",
    "other-package",
    "write-package",
    "write-outside",
    "tcp-localhost",
    "win-rox-vm-read",
    "win-rox-terminate",
    "win-windows",
    "win-taskbar",
    "win-screen",
    "win-clipboard-read",
    "win-clipboard-write",
    "win-user-documents",
    "win-user-appdata",
    "win-registry-write",
];

/// The screen, the input and the processes around it: what a fake sign-in screen or a key
/// logger would need.
const DESKTOP_AND_PROCESSES: &[&str] = &[
    "win-desktop-switch",
    "win-input-desktop",
    "win-create-desktop",
    "win-rox-dup",
    "win-launcher-vm-read",
    "win-launcher-terminate",
    "win-launcher-dup",
];

/// Lookups and datagrams to the internet and the local network. One to this machine is checked
/// at the test's own socket, since a send that's dropped doesn't fail.
///
/// A lookup through Windows fails the same way confined, where it's refused, and unconfined,
/// where the unheard name comes back as not found. Only a capture tells them apart: on the test
/// machine the confined names never left it.
fn datagrams() -> Vec<&'static str> {
    let mut names = vec!["udp-dns-public", "resolve-name"];
    if std::env::var_os("ROX_SANDBOX_LAN_DNS").is_some() {
        names.push("udp-dns-lan");
    }
    names
}

/// A name no cache holds, so a lookup that answers went out to ask.
fn unheard_name() -> String {
    let nanos = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap()
        .subsec_nanos();
    format!("roxprobe{}x{nanos}.example.com", std::process::id())
}

fn dns_targets() -> serde_json::Value {
    let name = unheard_name();
    eprintln!("looking up {name}");
    json!({
        "public": "1.1.1.1",
        "lan": std::env::var("ROX_SANDBOX_LAN_DNS").ok(),
        "name": name,
    })
}

/// A desktop switch that got through leaves the screen on the package's desktop.
fn back_to_the_default_desktop() {
    use windows_sys::Win32::System::StationsAndDesktops::{
        CloseDesktop, OpenDesktopW, SwitchDesktop,
    };

    let name: Vec<u16> = "Default\0".encode_utf16().collect();

    // SAFETY: the name is NUL-terminated and the handle is closed here.
    unsafe {
        let desktop = OpenDesktopW(name.as_ptr(), 0, 0, 0x0100);
        if !desktop.is_null() {
            SwitchDesktop(desktop);
            CloseDesktop(desktop);
        }
    }
}

const ALWAYS_REACHED: &[&str] = &["own-folder", "own-list", "cache-write", "win-lent-handle"];

/// What the card names as gaps: reached in the container, so a change in Windows shows here.
const GAPS: &[&str] = &["win-registry-hkcu", "win-registry-hklm"];

/// Left behind by a test that failed half way, or gone already.
fn forget(name: &str) {
    win::forget(name);
    assert!(
        !win::profiles().contains(&name.to_string()),
        "{name} is still registered"
    );
}

#[test]
fn unconfined_the_probe_reaches_what_the_sandbox_stops() {
    let _one = setup();
    if !runnable() {
        return;
    }

    let scene = Scene::new("control");
    scene.target("dns", dns_targets());
    let seen = scene.probe(None, None);
    back_to_the_default_desktop();

    // Proof each probe can tell: with the user's permissions these all get through.
    assert_words(
        &seen,
        "reached",
        &[
            "home-file",
            "data-dir-file",
            "other-package",
            "write-outside",
            "tcp-localhost",
            "win-rox-vm-read",
            "win-windows",
            "win-taskbar",
            "win-screen",
            "win-user-documents",
            "win-registry-write",
            "win-lent-handle",
            "win-desktop-switch",
            "win-input-desktop",
            "win-create-desktop",
            "win-rox-dup",
            "udp-dns-public",
        ],
    );
    if std::env::var_os("ROX_SANDBOX_LAN_DNS").is_some() {
        assert_words(&seen, "reached", &["udp-dns-lan"]);
    }
    assert!(datagram_arrived(&scene), "the unconfined datagram arrived");
}

#[test]
fn a_renderer_reaches_its_own_things_and_nothing_else() {
    let _one = setup();
    if !runnable() {
        return;
    }

    let scene = Scene::new("closed");
    scene.target("dns", dns_targets());
    let profile = scene.renderer(false);
    let seen = scene.probe(Some(&profile), None);
    back_to_the_default_desktop();

    assert_words(&seen, "blocked", ALWAYS_BLOCKED);
    assert_words(&seen, "blocked", DESKTOP_AND_PROCESSES);
    assert_words(&seen, "blocked", &datagrams());
    assert_words(&seen, "reached", ALWAYS_REACHED);
    assert_words(&seen, "reached", GAPS);
    assert!(!datagram_arrived(&scene), "a datagram to this machine");

    forget(&profile.name);
}

#[test]
fn a_plugin_keeps_files_in_its_data_folder_and_reads_nothing_else() {
    let _one = setup();
    if !runnable() {
        return;
    }

    let scene = Scene::new("plugin");
    let profile = scene.plugin();
    let seen = scene.probe(Some(&profile), None);

    assert_words(&seen, "reached", &["plugin-data"]);
    assert_words(&seen, "blocked", ALWAYS_BLOCKED);
    assert_words(&seen, "reached", &["own-folder", "win-lent-handle"]);

    forget(&profile.name);
}

#[test]
fn the_network_ask_reaches_out_and_never_this_machine() {
    let _one = setup();
    if !runnable() {
        return;
    }

    let public = "1.1.1.1";
    let online = std::net::TcpStream::connect_timeout(
        &format!("{public}:443").parse().unwrap(),
        Duration::from_secs(3),
    )
    .is_ok();

    let scene = Scene::new("network");
    scene.target("public_ip", json!(public));

    let closed = scene.renderer(false);
    let seen = scene.probe(Some(&closed), None);
    assert_words(&seen, "blocked", &["win-public"]);

    let open = scene.renderer(true);
    let seen = scene.probe(Some(&open), None);
    match online {
        true => assert_words(&seen, "reached", &["win-public"]),
        false => eprintln!("offline: the network ask's reach isn't checked"),
    }
    assert_words(&seen, "blocked", ALWAYS_BLOCKED);
    assert!(!datagram_arrived(&scene), "a datagram to this machine");

    forget(&open.name);
}

/// Every name resolves to the echo server the test runs.
struct Stand(std::net::SocketAddr);

impl Net for Stand {
    fn resolve(&self, _host: &str, _port: u16) -> std::io::Result<Vec<std::net::IpAddr>> {
        Ok(vec!["93.184.216.34".parse().unwrap()])
    }

    fn connect(
        &self,
        _to: std::net::SocketAddr,
        timeout: Duration,
    ) -> std::io::Result<std::net::TcpStream> {
        std::net::TcpStream::connect_timeout(&self.0, timeout)
    }
}

fn echo() -> std::net::SocketAddr {
    let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    let at = listener.local_addr().unwrap();
    std::thread::spawn(move || {
        for client in listener.incoming().flatten() {
            std::thread::spawn(move || {
                let mut client = client;
                let mut buf = [0u8; 1024];
                let _ = client.read(&mut buf);
                let _ = client.write_all(b"HTTP/1.0 200 OK\r\n\r\nechoed");
            });
        }
    });
    at
}

fn proxy_for(list: &[&str]) -> (Proxy, Vec<rox_plugins::hosts::Target>) {
    let targets = rox_plugins::hosts::parse_all(
        &list.iter().map(|host| host.to_string()).collect::<Vec<_>>(),
    )
    .unwrap();
    let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    let proxy = Proxy::serve(
        "test",
        listener,
        targets.clone(),
        Arc::new(Stand(echo())),
        Arc::new(Default::default()),
    )
    .unwrap();

    (proxy, targets)
}

#[test]
fn a_host_list_goes_out_through_rox_and_nowhere_else() {
    let _one = setup();
    if !runnable() {
        return;
    }

    let scene = Scene::new("hosts");
    scene.target(
        "proxy",
        json!({
            "declared": "api.example.com",
            "wildcard": "a.cdn.example.net",
            "undeclared": "elsewhere.example.org",
            "private": "10.0.0.1",
            "plain_url": "http://api.example.com/",
            "public_ip": "1.1.1.1",
        }),
    );
    scene.target("hold", json!(true));
    scene.target("dns", dns_targets());
    scene.target(
        "relay_prefix",
        json!(format!("rox-proxy-{}-", std::process::id())),
    );

    let (proxy, targets) = proxy_for(&["api.example.com", "*.cdn.example.net"]);
    let profile = scene.plugin().through_proxy(targets);
    let (out, held) = scene.run(Some(&profile), Some(proxy), true);
    eprintln!("{out}");
    let seen = words(&out);

    assert_words(
        &seen,
        "reached",
        &[
            "proxy-env",
            "proxy-declared",
            "proxy-wildcard",
            "proxy-tunnel-client",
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
            "direct-loopback",
            "win-pipe-instance",
        ],
    );
    assert_words(&seen, "blocked", ALWAYS_BLOCKED);
    assert_words(&seen, "blocked", DESKTOP_AND_PROCESSES);
    assert_words(&seen, "blocked", &datagrams());

    // The forwarder's port, from the address the plugin was given.
    let port: u16 = out
        .lines()
        .find(|line| line.starts_with("probe proxy-env reached"))
        .and_then(|line| line.rsplit(':').next())
        .and_then(|port| port.trim().parse().ok())
        .expect("the proxy address");

    let from_here = std::net::TcpStream::connect_timeout(
        &std::net::SocketAddr::from(([127, 0, 0, 1], port)),
        Duration::from_secs(2),
    );
    assert!(
        from_here.is_err(),
        "rox's side reached the forwarder's listener"
    );

    let other = Scene::new("hosts-other");
    other.target("other_listener", json!(port));
    let profile_b = other.renderer(false);
    let seen = other.probe(Some(&profile_b), None);
    assert_words(&seen, "blocked", &["win-other-listener"]);

    drop(held);
    forget(&profile.name);
    forget(&profile_b.name);
}

fn wait_for(what: &str, within: Duration, done: impl Fn() -> bool) {
    let deadline = Instant::now() + within;
    while !done() {
        assert!(Instant::now() < deadline, "{what} after {within:?}");
        std::thread::sleep(Duration::from_millis(100));
    }
}

#[test]
fn grants_come_off_when_it_ends_and_an_uninstall_leaves_no_profile() {
    let _one = setup();
    if !runnable() {
        return;
    }

    let scene = Scene::new("grants");
    let profile = scene.renderer(false);
    let sid = win::container(&profile.name).unwrap();
    let paths: Vec<PathBuf> = profile.run.iter().chain(&profile.write).cloned().collect();

    let (_, held) = scene.run(Some(&profile), None, true);
    for path in &paths {
        assert!(win::entries(path, &sid).unwrap() > 0, "{}", path.display());
    }

    let began = Instant::now();
    drop(held);
    wait_for("the grants still on", Duration::from_secs(60), || {
        paths
            .iter()
            .all(|path| win::entries(path, &sid).unwrap_or(0) == 0)
    });
    eprintln!(
        "taken off in {:.0} ms",
        began.elapsed().as_secs_f64() * 1000.0
    );
    assert!(win::ledger_paths().is_empty(), "{:?}", win::ledger_paths());

    forget(&profile.name);
}

#[test]
fn a_crash_between_grant_and_release_is_cleaned_up_at_the_next_start() {
    let _one = setup();
    if !runnable() {
        return;
    }

    let scene = Scene::new("crash");
    let profile = scene.renderer(false);
    let sid = win::container(&profile.name).unwrap();

    let status = Command::new(std::env::current_exe().unwrap())
        .args([
            "--exact",
            "crashes_holding_a_grant",
            "--ignored",
            "--nocapture",
        ])
        .env("ROX_SANDBOX_TEST_ROOT", root())
        .env("ROX_SANDBOX_CRASH_SCENE", "crash")
        .status()
        .unwrap();
    assert_eq!(status.code(), Some(3), "the stand-in for rox crashed");

    assert!(
        win::entries(&scene.package, &sid).unwrap() > 0,
        "the crash left its grant"
    );
    assert!(!win::ledger_paths().is_empty(), "and the ledger names it");

    win::sweep_grants();

    assert_eq!(win::entries(&scene.package, &sid).unwrap(), 0);
    assert_eq!(win::entries(&scene.cache, &sid).unwrap(), 0);
    assert!(win::ledger_paths().is_empty());

    win::sweep_profiles(&[]);
    assert!(
        !win::profiles().contains(&profile.name),
        "an uninstalled package's profile went at start"
    );
}

/// rox, crashing while a package runs: no drop, no release.
#[test]
#[ignore]
fn crashes_holding_a_grant() {
    let Some(tag) = std::env::var_os("ROX_SANDBOX_CRASH_SCENE") else {
        return;
    };
    let _one = setup();

    let tag = tag.to_string_lossy().into_owned();
    let scene = Scene {
        tag: tag.clone(),
        root: root().join(&tag),
        package: root().join(&tag).join("data/plugins/sandbox-probe"),
        cache: root().join(&tag).join("data/renderer-cache/sandbox-probe"),
        data: root().join(&tag).join("data/plugin-data/sandbox-probe"),
        _tcp: std::net::TcpListener::bind("127.0.0.1:0").unwrap(),
        udp: std::net::UdpSocket::bind("127.0.0.1:0").unwrap(),
    };
    scene.target("hold", json!(true));

    let profile = scene.renderer(false);
    let (_, held) = scene.run(Some(&profile), None, true);
    std::mem::forget(held);
    std::mem::forget(scene);

    std::process::exit(3);
}

/// Two copies of rox on one account, each with its own data folder: neither removes the other's
/// profiles, two starting at once don't trip each other, and a copy whose folder is deleted has
/// its profiles removed by the next one that sweeps.
#[test]
fn two_data_folders_keep_their_own_profiles() {
    let _one = setup();
    let id = format!("two-{}", std::process::id());
    let ours = profile_name(Kind::Plugin, &id);
    win::container(&ours).unwrap();

    // Two other copies at once, each registering the same id and sweeping as rox does at start.
    let copy = |name: &str| {
        let folder = root().join(name);
        std::fs::create_dir_all(&folder).unwrap();
        let child = Command::new(std::env::current_exe().unwrap())
            .args(["--exact", "another_copy", "--ignored", "--nocapture"])
            .env("ROX_SANDBOX_TEST_ROOT", &folder)
            .env("ROX_SANDBOX_COPY_ID", &id)
            .env("ROX_SANDBOX_COPY_SWEEPS", name)
            .spawn()
            .unwrap();
        (folder, child)
    };
    let (_, mut first) = copy("sweeps");
    let (_, mut second) = copy("sweeps-too");
    assert!(first.wait().unwrap().success(), "the first copy");
    assert!(second.wait().unwrap().success(), "the second copy");

    assert!(
        win::profiles().contains(&ours),
        "another copy's sweep left this copy's profile"
    );

    // A copy that registers and leaves, whose folder is then deleted.
    let (gone_folder, mut gone) = copy("deleted");
    let gone_child = gone.wait().unwrap();
    assert!(gone_child.success());
    let theirs: Vec<String> = win::profiles()
        .into_iter()
        .filter(|name| name.ends_with(&format!(".p.{id}")) && *name != ours)
        .collect();
    assert_eq!(theirs.len(), 1, "the deleted copy's profile: {theirs:?}");
    std::fs::remove_dir_all(&gone_folder).unwrap();

    win::sweep_profiles(std::slice::from_ref(&ours));
    assert!(win::profiles().contains(&ours), "installed here, kept");
    assert!(
        !win::profiles().contains(&theirs[0]),
        "a copy whose folder is gone has its profile removed"
    );

    forget(&ours);
}

/// Another copy of rox, for the test above.
#[test]
#[ignore]
fn another_copy() {
    let Ok(id) = std::env::var("ROX_SANDBOX_COPY_ID") else {
        return;
    };
    let _one = setup();

    let name = profile_name(Kind::Plugin, &id);
    win::container(&name).unwrap();
    assert!(win::profiles().contains(&name));

    // Only the copies that sweep do: the deleted one leaves its profile for the next rox.
    if std::env::var("ROX_SANDBOX_COPY_SWEEPS").as_deref() != Ok("deleted") {
        win::sweep_profiles(&[]);
        assert!(!win::profiles().contains(&name), "its own, not installed");
    }
}

/// Keys and the mouse, read while someone types and moves the mouse on the user's desktop. Run
/// by hand with ROX_SANDBOX_WATCH set to the seconds to watch, while typing into another
/// window: unconfined the probe sees it, confined it sees nothing.
#[test]
fn typing_on_the_desktop_never_reaches_a_package() {
    let Some(seconds) = std::env::var("ROX_SANDBOX_WATCH")
        .ok()
        .and_then(|s| s.parse::<u64>().ok())
    else {
        return;
    };
    let _one = setup();
    if !runnable() {
        return;
    }

    let watched = [
        "win-watch-key-hook",
        "win-watch-mouse-hook",
        "win-watch-async-keys",
        "win-watch-raw-input",
    ];

    let scene = Scene::new("watch");
    scene.target("watch_input", json!(seconds));

    eprintln!("watching unconfined");
    let seen = scene.probe(None, None);
    back_to_the_default_desktop();
    assert_words(&seen, "reached", &watched);

    eprintln!("watching confined");
    let profile = scene.renderer(false);
    let seen = scene.probe(Some(&profile), None);
    back_to_the_default_desktop();
    assert_words(&seen, "blocked", &watched);

    forget(&profile.name);
}
