//! The ffmpeg rox can fetch for someone who has none. It runs as a program of its own, never
//! linked, and nothing here is called without a click on Download.

use std::io::{BufReader, Read, Write};
use std::path::{Path, PathBuf};

use rox_net::download::{self, Failure, Progress, Source};

use super::FILE;

/// Static data: the checksum is the security boundary, so it can't come from the host it checks.
/// A new version means a new address, sizes, checksum and entry name together.
pub struct Build {
    os: &'static str,
    arch: &'static str,
    pub version: &'static str,
    pub packager: Packager,
    path: &'static str,
    pub bytes: u64,
    sha256: &'static str,
    entry: &'static str,
    pub unpacked: u64,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Packager {
    Imageio,
    MartinRiedl,
}

impl Packager {
    pub fn host(self) -> &'static str {
        match self {
            Packager::Imageio => "files.pythonhosted.org",
            Packager::MartinRiedl => "ffmpeg.martin-riedl.de",
        }
    }
}

static BUILDS: [Build; 6] = [
    Build {
        os: "linux",
        arch: "x86_64",
        version: "9.0.2",
        packager: Packager::Imageio,
        path: "packages/5d/14/3b70aad546d18016d41ab45f41046ea0ab857a9b353fdf12f3f07a7a6f15/imageio_ffmpeg-0.8.2-py3-none-manylinux_2_28_x86_64.whl",
        bytes: 67_998_765,
        sha256: "4749aa8d7c46c0c194373e97d0dba0b8cee66cd1c4fcea84a91ac37d46f79dc1",
        entry: "imageio_ffmpeg/binaries/ffmpeg-linux-x86_64-v9.0.2",
        unpacked: 172_692_552,
    },
    Build {
        os: "linux",
        arch: "aarch64",
        version: "9.0.2",
        packager: Packager::Imageio,
        path: "packages/1f/bb/215ed2738b3bc7ecfd2021d6017fcecfdd596615ff2ee4316e04ddd34868/imageio_ffmpeg-0.8.2-py3-none-manylinux_2_28_aarch64.whl",
        bytes: 60_956_994,
        sha256: "adc2265a001ea60b92b11898c01e47a4d1f3ff8443d7d5992c8e907dbfe8da92",
        entry: "imageio_ffmpeg/binaries/ffmpeg-linux-aarch64-v9.0.2",
        unpacked: 130_865_896,
    },
    Build {
        os: "windows",
        arch: "x86_64",
        version: "9.0.2",
        packager: Packager::Imageio,
        path: "packages/d9/07/73b19acba7237928a8199c5526d9370b842bf51db457c4cbe835d7d2b9cd/imageio_ffmpeg-0.8.2-py3-none-win_amd64.whl",
        bytes: 38_893_844,
        sha256: "c5d528e1daa9c17c71d7a600c31e1a0983ca739a20dd014159b2b7431b0b1ea7",
        entry: "imageio_ffmpeg/binaries/ffmpeg-win-x86_64-v9.0.2.exe",
        unpacked: 105_423_872,
    },
    Build {
        os: "windows",
        arch: "aarch64",
        version: "9.0.1",
        packager: Packager::Imageio,
        path: "packages/7f/d3/577da0f5ad1f7baec1e7c2052bf6a837de4799b634754a36374348da0184/imageio_ffmpeg-0.8.2-py3-none-win_arm64.whl",
        bytes: 37_500_044,
        sha256: "bfff5584740caa1e84375f53d3e7dc2dd12051d5c56e3bc3611c76c6e2300c76",
        entry: "imageio_ffmpeg/binaries/ffmpeg-win-aarch64-v9.0.1.exe",
        unpacked: 78_507_008,
    },
    Build {
        os: "macos",
        arch: "aarch64",
        version: "9.1",
        packager: Packager::MartinRiedl,
        path: "download/macos/arm64/1795207104_9.1/ffmpeg.zip",
        bytes: 28_623_086,
        sha256: "1f66e9a690a7f1c9e60b012379f8869c11818d1797f45b21dbb2f2564ba61ae1",
        entry: "ffmpeg",
        unpacked: 66_848_272,
    },
    Build {
        os: "macos",
        arch: "x86_64",
        version: "9.1",
        packager: Packager::MartinRiedl,
        path: "download/macos/amd64/1795212433_9.1/ffmpeg.zip",
        bytes: 34_064_287,
        sha256: "35b3d82cccc2c1d644d49d15f5e57eb913a08ef68f798042c90eecec62c51f1e",
        entry: "ffmpeg",
        unpacked: 95_329_264,
    },
];

impl Build {
    /// None on a system none of them runs on.
    pub fn here() -> Option<&'static Build> {
        Build::for_system(std::env::consts::OS, std::env::consts::ARCH)
    }

    fn for_system(os: &str, arch: &str) -> Option<&'static Build> {
        BUILDS
            .iter()
            .find(|build| build.os == os && build.arch == arch)
    }

    fn url(&self) -> String {
        format!("https://{}/{}", self.packager.host(), self.path)
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Failed {
    Cancelled,
    /// The archive or what's in it isn't what was pinned.
    WrongFile,
    WontRun(String),
    Other(String),
}

impl From<Failure> for Failed {
    fn from(failure: Failure) -> Failed {
        match failure {
            Failure::Cancelled => Failed::Cancelled,

            Failure::WrongChecksum { .. } | Failure::SizeOffered { .. } | Failure::RanPast(_) => {
                Failed::WrongFile
            }

            other => Failed::Other(other.to_string()),
        }
    }
}

fn local(path: &Path, e: &std::io::Error) -> Failed {
    Failed::Other(format!("{}: {e}", path.display()))
}

pub fn dir() -> PathBuf {
    dir_in(&rox_core::settings::data_dir())
}

fn dir_in(data_dir: &Path) -> PathBuf {
    data_dir.join("programs")
}

pub(super) fn path_in(data_dir: &Path) -> PathBuf {
    dir_in(data_dir).join(FILE)
}

/// The size of the downloaded ffmpeg, None when there isn't one.
pub fn size_on_disk() -> Option<u64> {
    let meta = std::fs::metadata(dir().join(FILE)).ok()?;
    meta.is_file().then_some(meta.len())
}

const ARCHIVE: &str = "ffmpeg-download.zip";

/// Windows only starts a name that ends in .exe.
const STAGED: &str = if cfg!(windows) {
    "ffmpeg-new.exe"
} else {
    "ffmpeg-new"
};

pub fn delete() -> Result<(), String> {
    delete_in(&dir())
}

fn delete_in(dir: &Path) -> Result<(), String> {
    for name in [FILE, STAGED, ARCHIVE] {
        remove(&dir.join(name)).map_err(|e| format!("{}: {e}", dir.join(name).display()))?;
    }

    // Stays when someone put a file of their own in it.
    let _ = std::fs::remove_dir(dir);
    Ok(())
}

fn remove(path: &Path) -> std::io::Result<()> {
    match std::fs::remove_file(path) {
        Err(e) if e.kind() != std::io::ErrorKind::NotFound => Err(e),
        _ => Ok(()),
    }
}

pub fn install(build: &Build, progress: &Progress) -> Result<(), Failed> {
    install_from(&build.url(), build, &dir(), progress, |path| {
        super::version(&path.to_string_lossy()).map(drop)
    })?;

    // Kept for the renders that ask next, so none of them has to start it.
    let _ = super::test_file(&dir().join(FILE).to_string_lossy());
    Ok(())
}

/// Nothing takes ffmpeg's name before it has matched its checksum and started once. A failed run
/// leaves neither the archive nor what came out of it.
fn install_from(
    url: &str,
    build: &Build,
    dir: &Path,
    progress: &Progress,
    start: impl FnOnce(&Path) -> Result<(), String>,
) -> Result<(), Failed> {
    std::fs::create_dir_all(dir).map_err(|e| local(dir, &e))?;
    let archive = dir.join(ARCHIVE);
    let staged = dir.join(STAGED);
    let source = Source {
        url: url.to_string(),
        redirects: 0,
    };

    let outcome = download::to_file(&source, &archive, build.bytes, build.sha256, progress)
        .map_err(Failed::from)
        .and_then(|()| unpack(&archive, &staged, build, progress))
        .and_then(|()| start(&staged).map_err(Failed::WontRun))
        .and_then(|()| match progress.stopping() {
            true => Err(Failed::Cancelled),
            false => {
                let done = dir.join(FILE);
                std::fs::rename(&staged, &done).map_err(|e| local(&done, &e))
            }
        });

    for left in [&archive, &staged] {
        if let Err(e) = remove(left) {
            log::warn!("ffmpeg download: {}: {e}", left.display());
        }
    }
    if outcome.is_err() {
        let _ = std::fs::remove_dir(dir);
    }

    outcome
}

/// Takes the one pinned entry and writes it to `staged`. No name in the archive decides where
/// anything is written.
fn unpack(archive: &Path, staged: &Path, build: &Build, progress: &Progress) -> Result<(), Failed> {
    let file = std::fs::File::open(archive).map_err(|e| local(archive, &e))?;
    let mut zip = zip::ZipArchive::new(BufReader::new(file)).map_err(|_| Failed::WrongFile)?;
    let mut entry = zip.by_name(build.entry).map_err(|_| Failed::WrongFile)?;

    let mut out = rox_package::fresh::file(staged).map_err(|e| local(staged, &e))?;
    let mut buffer = vec![0u8; 256 * 1024];
    let mut done: u64 = 0;
    loop {
        if progress.stopping() {
            return Err(Failed::Cancelled);
        }

        let read = entry.read(&mut buffer).map_err(|_| Failed::WrongFile)?;
        if read == 0 {
            break;
        }

        // The size an archive states for an entry is only its word, so this counts.
        done += read as u64;
        if done > build.unpacked {
            return Err(Failed::WrongFile);
        }
        out.write_all(&buffer[..read])
            .map_err(|e| local(staged, &e))?;
    }
    if done != build.unpacked {
        return Err(Failed::WrongFile);
    }

    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        out.set_permissions(std::fs::Permissions::from_mode(0o755))
            .map_err(|e| local(staged, &e))?;
    }

    out.sync_all().map_err(|e| local(staged, &e))
}

#[cfg(test)]
mod tests;
