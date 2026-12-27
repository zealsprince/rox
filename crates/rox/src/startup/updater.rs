//! Everything before the swap stays in rox's data dir, never the shared temp dir, where
//! another local user could swap the archive after its checksum passes.

use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex, OnceLock};
use std::time::Duration;

use sha2::{Digest, Sha256};

use crate::startup::updates::{self, Offer, Release};

/// Matches release.yml's matrix.
#[cfg(all(target_os = "linux", target_arch = "x86_64"))]
const PLATFORM: Option<&str> = Some("linux-x86_64.tar.gz");
#[cfg(all(target_os = "linux", target_arch = "aarch64"))]
const PLATFORM: Option<&str> = Some("linux-aarch64.tar.gz");
#[cfg(all(target_os = "macos", target_arch = "aarch64"))]
const PLATFORM: Option<&str> = Some("macos-aarch64.dmg");
#[cfg(all(target_os = "windows", target_arch = "x86_64"))]
const PLATFORM: Option<&str> = Some("windows-x86_64.zip");
#[cfg(all(target_os = "windows", target_arch = "aarch64"))]
const PLATFORM: Option<&str> = Some("windows-aarch64.zip");
#[cfg(not(any(
    all(target_os = "linux", target_arch = "x86_64"),
    all(target_os = "linux", target_arch = "aarch64"),
    all(target_os = "macos", target_arch = "aarch64"),
    all(target_os = "windows", target_arch = "x86_64"),
    all(target_os = "windows", target_arch = "aarch64"),
)))]
const PLATFORM: Option<&str> = None;

#[cfg(target_arch = "x86_64")]
const APPIMAGE: Option<&str> = Some("linux-x86_64.AppImage");
#[cfg(target_arch = "aarch64")]
const APPIMAGE: Option<&str> = Some("linux-aarch64.AppImage");
#[cfg(not(any(target_arch = "x86_64", target_arch = "aarch64")))]
const APPIMAGE: Option<&str> = None;

fn platform() -> Option<&'static str> {
    platform_for(rox_core::install::appimage())
}

fn platform_for(appimage: Option<&Path>) -> Option<&'static str> {
    match appimage {
        Some(_) if cfg!(target_os = "linux") => APPIMAGE,
        _ => PLATFORM,
    }
}

const SUMS: &str = "SHA256SUMS.txt";

fn work_dir() -> PathBuf {
    work_dir_in(&rox_core::settings::data_dir())
}

fn work_dir_in(data_dir: &Path) -> PathBuf {
    data_dir.join("update")
}

fn legacy_work_dir(temp_dir: &Path) -> PathBuf {
    temp_dir.join("rox-update")
}

#[derive(Clone)]
pub enum Status {
    Idle,
    Downloading(Arc<Progress>),
    Applied { version: String },
    Failed { error: String },
}

static STATE: Mutex<Status> = Mutex::new(Status::Idle);

pub fn status() -> Status {
    STATE.lock().unwrap().clone()
}

#[derive(Default)]
pub struct Progress {
    done: AtomicU64,
    total: AtomicU64,
}

impl Progress {
    pub fn fraction(&self) -> f32 {
        let total = self.total.load(Ordering::Relaxed);
        if total == 0 {
            return 0.0;
        }
        (self.done.load(Ordering::Relaxed) as f32 / total as f32).clamp(0.0, 1.0)
    }
}

pub fn can_update() -> bool {
    static CAN: OnceLock<bool> = OnceLock::new();
    *CAN.get_or_init(|| platform().is_some() && install_writable())
}

/// gpui's restart would run the replaced AppImage mount and paste the path into bash unquoted.
pub fn relaunch(cx: &mut gpui::App) {
    #[cfg(target_os = "linux")]
    {
        if let Some(appimage) = rox_core::install::appimage() {
            match spawn_relauncher(std::process::id(), appimage) {
                Ok(()) => cx.quit(),
                Err(e) => log::error!("update: can't spawn the relauncher: {e}"),
            }
            return;
        }
    }

    cx.restart();
}

/// Both values arrive as positional arguments, so the shell never parses the path.
#[cfg(target_os = "linux")]
fn spawn_relauncher(pid: u32, appimage: &Path) -> std::io::Result<()> {
    use std::os::unix::process::CommandExt as _;
    use std::process::{Command, Stdio};

    Command::new("/bin/sh")
        .arg("-c")
        .arg("while kill -0 \"$1\" 2>/dev/null; do sleep 0.1; done; exec \"$2\"")
        .arg("sh")
        .arg(pid.to_string())
        .arg(appimage)
        .process_group(0)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
        .map(drop)
}

/// Refuses a major: only [`begin_confirmed`] installs one.
pub fn begin(release: &Release) -> Option<impl FnOnce() + Send + 'static + use<>> {
    start(release, false)
}

/// The About window's confirm step, the one way into a major.
pub fn begin_confirmed(release: &Release) -> Option<impl FnOnce() + Send + 'static + use<>> {
    start(release, true)
}

fn start(release: &Release, confirmed: bool) -> Option<impl FnOnce() + Send + 'static + use<>> {
    let progress = Arc::new(Progress::default());
    {
        let mut state = STATE.lock().unwrap();
        match *state {
            Status::Downloading(_) | Status::Applied { .. } => return None,
            _ => *state = Status::Downloading(progress.clone()),
        }
    }
    let release = release.clone();
    Some(move || {
        let outcome = download_and_apply(&release, confirmed, &progress);
        let mut state = STATE.lock().unwrap();
        *state = match outcome {
            Ok(version) => {
                log::info!("update: {version} applied, a restart runs it");
                Status::Applied { version }
            }
            Err(error) => {
                log::warn!("update: {error}");
                Status::Failed { error }
            }
        };
    })
}

pub fn clean_leftovers() {
    remove_any(&work_dir());
    sweep_legacy(&legacy_work_dir(&std::env::temp_dir()));
    if let Ok(target) = install_target() {
        remove_any(&sibling(&target, "new"));
        remove_any(&sibling(&target, "old"));
        #[cfg(not(target_os = "macos"))]
        {
            let helper = target.with_file_name(helper_name());
            remove_any(&sibling(&helper, "new"));
            remove_any(&sibling(&helper, "old"));
        }
    }
}

fn download_and_apply(
    release: &Release,
    confirmed: bool,
    progress: &Progress,
) -> Result<String, String> {
    let release = if release.assets.is_empty() {
        updates::fetch_latest()?
    } else {
        release.clone()
    };
    if !release.is_new() {
        return Err(rox_i18n::t!("updater-already-latest").to_string());
    }

    // After the refetch, which can land on a different release than the one the window showed.
    if !may_install(&release, confirmed) {
        return Err(rox_i18n::t!("updater-release-changed").to_string());
    }

    let archive = fetch_verified(&release, progress)?;
    let applied = apply(&archive);
    let _ = std::fs::remove_file(&archive);
    applied.map(|()| release.version.clone())
}

fn may_install(release: &Release, confirmed: bool) -> bool {
    match release.offer() {
        Offer::Update => true,
        Offer::Bridge => confirmed,
        Offer::Notice => false,
    }
}

/// From major 2 on the name drops the `v`, so no 1.x before the bridge finds a 2.x file.
fn asset_name(version: &str, platform: &str) -> String {
    match semver::Version::parse(version) {
        Ok(parsed) if parsed.major >= 2 => format!("rox-{version}-{platform}"),
        _ => format!("rox-v{version}-{platform}"),
    }
}

fn fetch_verified(release: &Release, progress: &Progress) -> Result<PathBuf, String> {
    let platform = platform().ok_or_else(|| rox_i18n::t_static("updater-no-release-build"))?;
    let name = asset_name(&release.version, platform);
    let asset = release
        .assets
        .iter()
        .find(|a| a.name == name)
        .ok_or_else(|| rox_i18n::t!("updater-no-asset", name = name.clone()).to_string())?;
    let sums = release
        .assets
        .iter()
        .find(|a| a.name == SUMS)
        .ok_or_else(|| rox_i18n::t!("updater-no-checksums", sums = SUMS.to_string()).to_string())?;

    let manifest = fetch_sums(&sums.url)?;
    let expected = expected_sum(&manifest, &name).ok_or_else(|| {
        rox_i18n::t!(
            "updater-checksum-missing-entry",
            sums = SUMS.to_string(),
            name = name.clone()
        )
        .to_string()
    })?;

    let dir = work_dir();
    rox_package::fresh::dir(&dir).map_err(|e| format!("{}: {e}", dir.display()))?;
    let archive = dir.join(&name);
    download(&asset.url, asset.bytes, &expected, &archive, progress)?;
    Ok(archive)
}

fn agent() -> &'static ureq::Agent {
    static AGENT: OnceLock<ureq::Agent> = OnceLock::new();
    AGENT.get_or_init(|| {
        ureq::AgentBuilder::new()
            .user_agent(concat!(
                "rox/",
                env!("CARGO_PKG_VERSION"),
                " (",
                rox_core::repo_url!(""),
                ")"
            ))
            .timeout_connect(Duration::from_secs(15))
            .timeout_read(Duration::from_secs(30))
            .build()
    })
}

fn fetch_sums(url: &str) -> Result<String, String> {
    agent()
        .get(url)
        .call()
        .map_err(|e| rox_net::providers::net_reason(&e))?
        .into_string()
        .map_err(|e| e.to_string())
}

fn expected_sum(manifest: &str, name: &str) -> Option<String> {
    manifest.lines().find_map(|line| {
        let mut tokens = line.split_whitespace();
        let hash = tokens.next()?;
        let file = tokens.next_back().unwrap_or(hash);
        (file.trim_start_matches('*') == name && hash.len() == 64)
            .then(|| hash.to_ascii_lowercase())
    })
}

fn download(
    url: &str,
    bytes: u64,
    expected: &str,
    path: &Path,
    progress: &Progress,
) -> Result<(), String> {
    progress.total.store(bytes, Ordering::Relaxed);
    let response = agent()
        .get(url)
        .call()
        .map_err(|e| rox_net::providers::net_reason(&e))?;

    if let Some(claimed) = response
        .header("Content-Length")
        .and_then(|v| v.parse::<u64>().ok())
        && claimed != bytes
    {
        return Err(
            rox_i18n::t!("updater-size-mismatch", claimed = claimed, bytes = bytes).to_string(),
        );
    }
    let part = path.with_extension("part");
    let outcome = stream(response.into_reader(), &part, bytes, expected, progress);
    match outcome {
        Ok(()) => std::fs::rename(&part, path).map_err(|e| format!("{}: {e}", path.display())),
        Err(reason) => {
            let _ = std::fs::remove_file(&part);
            Err(reason)
        }
    }
}

fn stream(
    mut body: impl std::io::Read,
    part: &Path,
    bytes: u64,
    expected: &str,
    progress: &Progress,
) -> Result<(), String> {
    use std::io::Write;
    let mut out = std::io::BufWriter::new(
        rox_package::fresh::file(part).map_err(|e| format!("{}: {e}", part.display()))?,
    );
    let mut hasher = Sha256::new();
    let mut buffer = vec![0u8; 64 * 1024];
    let mut done: u64 = 0;
    loop {
        let read = body.read(&mut buffer).map_err(|e| e.to_string())?;
        if read == 0 {
            break;
        }
        // Never write past the stated size, so an endless stream can't fill the disk.
        done += read as u64;
        if done > bytes {
            return Err(rox_i18n::t!("updater-overran").to_string());
        }
        hasher.update(&buffer[..read]);
        out.write_all(&buffer[..read])
            .map_err(|e| format!("{}: {e}", part.display()))?;
        progress.done.store(done, Ordering::Relaxed);
    }
    out.flush().map_err(|e| e.to_string())?;
    if done != bytes {
        return Err(rox_i18n::t!("updater-short", done = done, bytes = bytes).to_string());
    }
    let digest = hex(&hasher.finalize());
    if digest != expected {
        return Err(rox_i18n::t!(
            "updater-checksum-mismatch",
            digest = digest,
            expected = expected.to_string()
        )
        .to_string());
    }
    Ok(())
}

fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|b| format!("{b:02x}")).collect()
}

#[cfg(not(target_os = "macos"))]
fn install_target() -> Result<PathBuf, String> {
    if let Some(appimage) = rox_core::install::appimage() {
        return Ok(appimage.to_path_buf());
    }

    std::env::current_exe().map_err(|e| format!("can't locate the running executable: {e}"))
}

#[cfg(target_os = "macos")]
fn install_target() -> Result<PathBuf, String> {
    bundle_root().ok_or_else(|| "not running from an app bundle".into())
}

#[cfg(target_os = "macos")]
fn bundle_root() -> Option<PathBuf> {
    let exe = std::env::current_exe().ok()?;
    exe.ancestors()
        .find(|dir| dir.extension().is_some_and(|ext| ext == "app"))
        .map(Path::to_path_buf)
}

fn sibling(target: &Path, suffix: &str) -> PathBuf {
    let name = target.file_name().unwrap_or_default().to_string_lossy();
    target.with_file_name(format!("{name}.{suffix}"))
}

/// The temp dir is shared on Linux: a folder another user owns there stays. A link goes as a link.
fn sweep_legacy(path: &Path) {
    let Ok(meta) = std::fs::symlink_metadata(path) else {
        return;
    };

    #[cfg(target_os = "linux")]
    {
        use std::os::unix::fs::MetadataExt as _;

        // SAFETY: geteuid takes nothing and can't fail.
        if meta.uid() != unsafe { libc::geteuid() } {
            return;
        }
    }

    #[cfg(not(target_os = "linux"))]
    let _ = meta;

    remove_any(path);
}

fn remove_any(path: &Path) {
    let Ok(meta) = std::fs::symlink_metadata(path) else {
        return;
    };
    let _ = if meta.is_dir() {
        std::fs::remove_dir_all(path)
    } else {
        std::fs::remove_file(path)
    };
}

#[cfg(not(target_os = "macos"))]
fn install_writable() -> bool {
    rox_core::settings::portable_available()
}

#[cfg(target_os = "macos")]
fn install_writable() -> bool {
    let Some(dir) = bundle_root().and_then(|app| app.parent().map(Path::to_path_buf)) else {
        return false;
    };
    let probe = dir.join(".rox-write-probe");
    match std::fs::write(&probe, b"") {
        Ok(()) => {
            let _ = std::fs::remove_file(&probe);
            true
        }
        Err(_) => false,
    }
}

#[cfg(target_os = "macos")]
fn apply(archive: &Path) -> Result<(), String> {
    let target = install_target()?;
    let staged = sibling(&target, "new");
    remove_any(&staged);
    stage(archive, &staged)?;
    swap(&staged, &target)
}

#[cfg(not(target_os = "macos"))]
fn apply(archive: &Path) -> Result<(), String> {
    let target = install_target()?;

    #[cfg(target_os = "linux")]
    {
        if rox_core::install::appimage().is_some() {
            return apply_appimage(archive, &target);
        }
    }

    let binary = format!("rox{}", std::env::consts::EXE_SUFFIX);
    let helper_target = target.with_file_name(helper_name());
    let staged = sibling(&target, "new");
    let helper_staged = sibling(&helper_target, "new");
    remove_any(&staged);
    remove_any(&helper_staged);
    if !stage(archive, &binary, &staged)? {
        return Err(format!("the archive holds no {binary}"));
    }

    if stage(archive, &helper_name(), &helper_staged)? {
        swap(&helper_staged, &helper_target)?;
    }
    swap(&staged, &target)
}

#[cfg(target_os = "linux")]
fn apply_appimage(archive: &Path, target: &Path) -> Result<(), String> {
    use std::os::unix::fs::PermissionsExt;

    let staged = sibling(target, "new");
    remove_any(&staged);
    rox_package::fresh::copy(archive, &staged).map_err(|e| format!("{}: {e}", staged.display()))?;
    std::fs::set_permissions(&staged, std::fs::Permissions::from_mode(0o755))
        .map_err(|e| format!("{}: {e}", staged.display()))?;

    // Synced before the rename, so a power cut can't leave the name on unwritten bytes.
    std::fs::File::open(&staged)
        .and_then(|file| file.sync_all())
        .map_err(|e| format!("{}: {e}", staged.display()))?;

    swap(&staged, target)
}

#[cfg(not(target_os = "macos"))]
fn helper_name() -> String {
    format!("rox-mcp{}", std::env::consts::EXE_SUFFIX)
}

#[cfg(target_os = "linux")]
fn stage(archive: &Path, name: &str, staged: &Path) -> Result<bool, String> {
    use std::os::unix::fs::PermissionsExt;
    let file = std::fs::File::open(archive).map_err(|e| format!("{}: {e}", archive.display()))?;
    let mut tar = tar::Archive::new(flate2::read::GzDecoder::new(file));
    for entry in tar.entries().map_err(|e| e.to_string())? {
        let mut entry = entry.map_err(|e| e.to_string())?;
        let is_binary = entry.header().entry_type().is_file()
            && entry
                .path()
                .is_ok_and(|p| p.file_name().is_some_and(|n| n == name));
        if !is_binary {
            continue;
        }
        let mut out =
            rox_package::fresh::file(staged).map_err(|e| format!("{}: {e}", staged.display()))?;
        std::io::copy(&mut entry, &mut out).map_err(|e| e.to_string())?;
        out.sync_all().map_err(|e| e.to_string())?;
        std::fs::set_permissions(staged, std::fs::Permissions::from_mode(0o755))
            .map_err(|e| e.to_string())?;
        return Ok(true);
    }
    Ok(false)
}

#[cfg(windows)]
fn stage(archive: &Path, name: &str, staged: &Path) -> Result<bool, String> {
    let file = std::fs::File::open(archive).map_err(|e| format!("{}: {e}", archive.display()))?;
    let mut zip = zip::ZipArchive::new(file).map_err(|e| e.to_string())?;
    let mut entry = match zip.by_name(name) {
        Ok(entry) => entry,
        Err(_) => return Ok(false),
    };
    let mut out =
        rox_package::fresh::file(staged).map_err(|e| format!("{}: {e}", staged.display()))?;
    std::io::copy(&mut entry, &mut out).map_err(|e| e.to_string())?;
    out.sync_all().map_err(|e| e.to_string())?;
    Ok(true)
}

#[cfg(target_os = "macos")]
fn stage(archive: &Path, staged: &Path) -> Result<(), String> {
    use std::process::Command;
    let mount = std::env::temp_dir().join("rox-update-mount");
    run_tool(
        Command::new("hdiutil")
            .args(["attach", "-nobrowse", "-readonly", "-mountpoint"])
            .arg(&mount)
            .arg(archive),
    )?;
    let copied = (|| {
        let app = mount.join("rox.app");
        if !app.exists() {
            return Err("the disk image holds no rox.app".to_string());
        }
        run_tool(Command::new("ditto").arg(&app).arg(staged))
    })();
    let _ = Command::new("hdiutil")
        .args(["detach", "-force"])
        .arg(&mount)
        .output();
    copied
}

#[cfg(target_os = "macos")]
fn run_tool(command: &mut std::process::Command) -> Result<(), String> {
    let output = command.output().map_err(|e| e.to_string())?;
    if output.status.success() {
        Ok(())
    } else {
        Err(String::from_utf8_lossy(&output.stderr).trim().to_string())
    }
}

#[cfg(target_os = "linux")]
fn swap(staged: &Path, target: &Path) -> Result<(), String> {
    std::fs::rename(staged, target).map_err(|e| format!("{}: {e}", target.display()))
}

/// A running exe can't be replaced but can be renamed. A failed second rename rolls back.
#[cfg(windows)]
fn swap(staged: &Path, target: &Path) -> Result<(), String> {
    let old = sibling(target, "old");
    remove_any(&old);
    std::fs::rename(target, &old).map_err(|e| format!("{}: {e}", target.display()))?;
    if let Err(e) = std::fs::rename(staged, target) {
        let _ = std::fs::rename(&old, target);
        return Err(format!("{}: {e}", target.display()));
    }

    Ok(())
}

#[cfg(target_os = "macos")]
fn swap(staged: &Path, target: &Path) -> Result<(), String> {
    let old = sibling(target, "old");
    remove_any(&old);
    std::fs::rename(target, &old).map_err(|e| format!("{}: {e}", target.display()))?;
    if let Err(e) = std::fs::rename(staged, target) {
        let _ = std::fs::rename(&old, target);
        return Err(format!("{}: {e}", target.display()));
    }
    remove_any(&old);
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_manifest_parser_reads_sha256sum_lines() {
        let manifest = concat!(
            "0123456789abcdef0123456789abcdef0123456789abcdef0123456789abcdef  rox-v1.2.0-linux-x86_64.tar.gz\n",
            "ABCDEF6789abcdef0123456789abcdef0123456789abcdef0123456789abcdef *rox-v1.2.0-windows-x86_64.zip\n",
            "deadbeef  something else entirely\n",
        );
        assert_eq!(
            expected_sum(manifest, "rox-v1.2.0-linux-x86_64.tar.gz").as_deref(),
            Some("0123456789abcdef0123456789abcdef0123456789abcdef0123456789abcdef")
        );
        assert_eq!(
            expected_sum(manifest, "rox-v1.2.0-windows-x86_64.zip").as_deref(),
            Some("abcdef6789abcdef0123456789abcdef0123456789abcdef0123456789abcdef")
        );
        assert_eq!(expected_sum(manifest, "something else entirely"), None);
        assert_eq!(expected_sum(manifest, "rox-v1.2.0-macos-aarch64.dmg"), None);
    }

    /// The updater looks for the binaries by file name anywhere in the tarball.
    #[test]
    fn no_shipped_license_file_has_a_binarys_name() {
        let folder = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../licenses");
        for entry in std::fs::read_dir(folder).unwrap() {
            let name = entry.unwrap().file_name();
            let binaries = ["rox", "rox-mcp", "rox.exe", "rox-mcp.exe"];
            assert!(!binaries.iter().any(|binary| name == *binary), "{name:?}");
        }
    }

    #[cfg(target_os = "linux")]
    #[test]
    fn the_binaries_stage_from_a_tarball_with_the_license_list() {
        let dir = tempfile::tempdir().unwrap();
        let archive = dir.path().join("rox.tar.gz");
        let file = std::fs::File::create(&archive).unwrap();
        let gz = flate2::write::GzEncoder::new(file, flate2::Compression::fast());
        let mut tar = tar::Builder::new(gz);
        for (path, body) in [
            ("rox-9.0.0-linux-x86_64/THIRD-PARTY.txt", "text"),
            ("rox-9.0.0-linux-x86_64/rox-mcp", "the server"),
            ("rox-9.0.0-linux-x86_64/rox", "the app"),
        ] {
            let mut header = tar::Header::new_gnu();
            header.set_size(body.len() as u64);
            header.set_mode(0o755);
            tar.append_data(&mut header, path, body.as_bytes()).unwrap();
        }
        tar.into_inner().unwrap().finish().unwrap();

        for (name, body) in [("rox", "the app"), ("rox-mcp", "the server")] {
            let staged = dir.path().join(name);
            assert_eq!(stage(&archive, name, &staged), Ok(true));
            assert_eq!(std::fs::read_to_string(&staged).unwrap(), body);
        }
    }

    #[test]
    fn the_artifact_name_follows_the_releases_major() {
        assert_eq!(
            asset_name("1.36.5", "linux-x86_64.tar.gz"),
            "rox-v1.36.5-linux-x86_64.tar.gz"
        );
        assert_eq!(
            asset_name("1.37.0-rc.1", "windows-x86_64.zip"),
            "rox-v1.37.0-rc.1-windows-x86_64.zip"
        );
        assert_eq!(
            asset_name("2.0.0", "linux-x86_64.tar.gz"),
            "rox-2.0.0-linux-x86_64.tar.gz"
        );
        assert_eq!(
            asset_name("2.0.0-rc.1", "macos-aarch64.dmg"),
            "rox-2.0.0-rc.1-macos-aarch64.dmg"
        );
        assert_eq!(
            asset_name("1.36.5", "linux-x86_64.AppImage"),
            "rox-v1.36.5-linux-x86_64.AppImage"
        );
        assert_eq!(
            asset_name("2.1.0", "linux-x86_64.AppImage"),
            "rox-2.1.0-linux-x86_64.AppImage"
        );
    }

    #[test]
    fn a_major_installs_only_through_the_confirm_step() {
        let current = semver::Version::parse(updates::CURRENT).unwrap();
        let release = |version: String| Release {
            version,
            url: String::new(),
            assets: Vec::new(),
            bridge_from: None,
        };
        let own = release(format!("{}.999.0", current.major));
        let next = release(format!("{}.0.0", current.major + 1));
        let further = release(format!("{}.0.0", current.major + 2));

        assert!(may_install(&own, false));
        assert!(may_install(&own, true));
        assert!(!may_install(&further, true));
        assert!(!may_install(&next, false));
        assert_eq!(
            may_install(&next, true),
            updates::BRIDGE_TO == Some(current.major + 1)
        );

        // The next major converts from another release of this major, so even
        // the confirm step can't take it.
        let refused = Release {
            bridge_from: Some(format!("{}.0.0-alpha.0", current.major)),
            ..next.clone()
        };
        assert!(!may_install(&refused, true));

        let marked = Release {
            bridge_from: Some(updates::CURRENT.to_string()),
            ..next
        };
        assert_eq!(
            may_install(&marked, true),
            may_install(&release(format!("{}.0.0", current.major + 1)), true)
        );
    }

    #[test]
    fn a_sibling_rides_the_targets_own_name() {
        assert_eq!(
            sibling(Path::new("/opt/rox/rox"), "new"),
            Path::new("/opt/rox/rox.new")
        );
        assert_eq!(
            sibling(Path::new("/opt/rox/rox.exe"), "old"),
            Path::new("/opt/rox/rox.exe.old")
        );
        assert_eq!(
            sibling(Path::new("/Applications/rox.app"), "old"),
            Path::new("/Applications/rox.app.old")
        );
    }

    #[test]
    fn the_download_is_staged_in_the_data_dir_and_never_the_temp_dir() {
        let data = Path::new("/home/me/.local/share/rox");
        let temp = Path::new("/tmp");

        assert_eq!(
            work_dir_in(data),
            Path::new("/home/me/.local/share/rox/update")
        );
        assert!(!work_dir_in(data).starts_with(temp));
        assert_eq!(legacy_work_dir(temp), Path::new("/tmp/rox-update"));
    }

    #[cfg(unix)]
    #[test]
    fn the_old_temp_dir_staging_is_swept_and_a_link_there_is_not_followed() {
        let tmp = tempfile::tempdir().unwrap();
        let dir = tmp
            .path()
            .join(format!("rox-legacy-test-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();

        let old = legacy_work_dir(&dir);
        std::fs::create_dir_all(&old).unwrap();
        std::fs::write(old.join("rox-v1.9.0-linux-x86_64.tar.gz"), b"left over").unwrap();
        sweep_legacy(&old);
        assert!(old.symlink_metadata().is_err(), "a 1.x leftover is gone");

        let elsewhere = dir.join("elsewhere");
        std::fs::create_dir_all(&elsewhere).unwrap();
        std::fs::write(elsewhere.join("keep"), b"not yours").unwrap();
        std::os::unix::fs::symlink(&elsewhere, &old).unwrap();
        sweep_legacy(&old);
        assert!(old.symlink_metadata().is_err(), "the link itself goes");
        assert_eq!(std::fs::read(elsewhere.join("keep")).unwrap(), b"not yours");

        std::fs::remove_dir_all(&dir).ok();
    }

    #[test]
    fn a_wrong_body_never_lands() {
        let tmp = tempfile::tempdir().unwrap();
        let dir = tmp
            .path()
            .join(format!("rox-updater-test-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let part = dir.join("artifact.part");
        let sum = "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad";
        let progress = Progress::default();

        assert!(stream(&b"abc"[..], &part, 3, sum, &progress).is_ok());
        assert_eq!(progress.done.load(Ordering::Relaxed), 3);

        let short = stream(&b"ab"[..], &part, 3, sum, &progress).unwrap_err();
        assert_eq!(
            short,
            rox_i18n::t!("updater-short", done = 2u64, bytes = 3u64).to_string(),
            "{short}"
        );

        let wrong = stream(&b"abd"[..], &part, 3, sum, &progress).unwrap_err();
        assert_ne!(wrong, short, "{wrong}");
        assert_ne!(
            wrong,
            rox_i18n::t!("updater-overran").to_string(),
            "{wrong}"
        );

        let flood = stream(&b"abcdefgh"[..], &part, 3, sum, &progress).unwrap_err();
        assert_eq!(
            flood,
            rox_i18n::t!("updater-overran").to_string(),
            "{flood}"
        );

        std::fs::remove_dir_all(&dir).ok();
    }

    #[test]
    #[ignore = "hits the network and downloads a whole release artifact"]
    fn downloads_and_verifies_the_latest_release() {
        let release = updates::fetch_latest().expect("the latest release answers");
        let progress = Progress::default();
        let archive = fetch_verified(&release, &progress).expect("the artifact lands and verifies");
        assert!(archive.exists());
        assert_eq!(progress.fraction(), 1.0);
        let _ = std::fs::remove_file(&archive);
    }

    #[cfg(all(
        target_os = "linux",
        any(target_arch = "x86_64", target_arch = "aarch64")
    ))]
    #[test]
    fn an_appimage_run_resolves_its_own_artifact() {
        let named = |kind: &str| format!("linux-{}.{kind}", std::env::consts::ARCH);

        assert_eq!(
            platform_for(Some(Path::new("/home/me/Apps/rox.AppImage"))),
            Some(named("AppImage").as_str())
        );
        assert_eq!(platform_for(None), Some(named("tar.gz").as_str()));
    }

    #[cfg(target_os = "linux")]
    #[test]
    fn an_appimage_swaps_in_as_one_executable_file() {
        use std::os::unix::fs::PermissionsExt;

        let tmp = tempfile::tempdir().unwrap();
        let dir = tmp
            .path()
            .join(format!("rox-appimage-test-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let target = dir.join("rox.AppImage");
        let archive = dir
            .join("download")
            .join("rox-v9.9.9-linux-x86_64.AppImage");
        std::fs::create_dir_all(archive.parent().unwrap()).unwrap();
        std::fs::write(&target, b"old build").unwrap();
        std::fs::write(&archive, b"new build").unwrap();
        std::fs::set_permissions(&archive, std::fs::Permissions::from_mode(0o644)).unwrap();

        apply_appimage(&archive, &target).unwrap();

        assert_eq!(std::fs::read(&target).unwrap(), b"new build");
        let mode = std::fs::metadata(&target).unwrap().permissions().mode();
        assert_eq!(mode & 0o777, 0o755, "mode {mode:o}");
        assert!(!sibling(&target, "new").exists(), "no stage left behind");
        assert!(archive.exists());

        std::fs::remove_dir_all(&dir).ok();
    }

    #[test]
    fn a_fraction_is_bounded_even_when_the_counters_are_not() {
        let progress = Progress::default();
        assert_eq!(progress.fraction(), 0.0, "no total, no bar");
        progress.total.store(100, Ordering::Relaxed);
        progress.done.store(25, Ordering::Relaxed);
        assert!((progress.fraction() - 0.25).abs() < 1e-6);
        progress.done.store(400, Ordering::Relaxed);
        assert_eq!(progress.fraction(), 1.0);
    }
}
