//! Pictures shared with other programs on the same machine: Spout on Windows, and Syphon on
//! macOS behind the same types.
//!
//! A sender publishes a picture rox already has, as pixels or as a texture of rox's own to copy
//! from. The platform side owns whatever surface the other programs read, so nothing here ever
//! hands a caller a surface to draw into. A receiver opens another program's picture on a device
//! and a thread of its own and gives back pixels rox owns. Nothing here runs on the caller's
//! thread past a channel send or a lock on a finished frame, and nothing waits on a lock another
//! program holds: such a lock is tried once and the frame is skipped.
//!
//! Every type exists on every platform. Where there's no backend, [`available`] is false, a
//! [`Directory`] stays empty and starting a [`Sender`] or a [`Receiver`] answers
//! [`Error::Unsupported`].

use std::fmt;
use std::sync::Arc;

#[cfg(windows)]
mod spout;
#[cfg(windows)]
use spout as backend;

#[cfg(target_os = "macos")]
mod syphon;
#[cfg(target_os = "macos")]
use syphon as backend;
#[cfg(target_os = "macos")]
pub use syphon::Surface;

#[cfg(not(any(windows, target_os = "macos")))]
mod none;
#[cfg(not(any(windows, target_os = "macos")))]
use none as backend;

/// The largest picture a receiver copies out, per side, whatever the sender made.
pub const MAX_SIDE: u32 = 8192;

/// Whether this platform has a backend at all.
pub fn available() -> bool {
    backend::AVAILABLE
}

/// The app part of the ids this program's own senders are listed under: empty with Spout, the
/// app's name with Syphon.
pub fn own_app() -> String {
    backend::own_app()
}

/// Whether a [`Directory`] lists this process's own senders and a [`Receiver`] can open one.
/// Spout's list is by name alone, so it does. Syphon tells each server apart and leaves this
/// process's out, so a sender listed there under one of this program's names is another copy
/// of the program.
pub fn lists_own() -> bool {
    backend::LISTS_OWN
}

/// One sender as other programs see it. Spout names a sender only by `name` and leaves `app`
/// empty. Syphon names a server by both, and its `name` may be empty.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct SenderId {
    pub app: String,
    pub name: String,
}

impl SenderId {
    pub fn named(name: impl Into<String>) -> Self {
        Self {
            app: String::new(),
            name: name.into(),
        }
    }
}

impl fmt::Display for SenderId {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        if self.app.is_empty() {
            f.write_str(&self.name)
        } else if self.name.is_empty() {
            f.write_str(&self.app)
        } else {
            write!(f, "{} - {}", self.app, self.name)
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Error {
    /// No backend on this platform.
    Unsupported,
    /// The name is empty or too long for the protocol.
    BadName,
    /// Every name from the one asked for through its `_99` is another program's.
    NameTaken,
    /// The graphics device was removed or stopped answering.
    DeviceLost,
    /// Wider or taller than [`MAX_SIDE`].
    TooLarge { width: u32, height: u32 },
    /// A sender's texture didn't open on the receiver's graphics card, which is the card rox
    /// draws on. The receiver keeps watching in case the sender makes another.
    OtherAdapter,
    /// The platform refused, with its reason. For logs, not for the user.
    Platform(String),
}

impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Error::Unsupported => f.write_str("not supported on this platform"),
            Error::BadName => f.write_str("a sender name has to be 1 to 255 bytes"),
            Error::NameTaken => f.write_str("every name like that one is taken"),
            Error::DeviceLost => f.write_str("the graphics device was lost"),
            Error::TooLarge { width, height } => {
                write!(f, "a {width}x{height} picture is past the limit")
            }
            Error::OtherAdapter => f.write_str("the texture doesn't open on this graphics card"),
            Error::Platform(why) => f.write_str(why),
        }
    }
}

impl std::error::Error for Error {}

/// How a picture's colour channels relate to its alpha.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Alpha {
    Straight,
    Premultiplied,
}

/// A picture rox hands a sender. The sender copies it, so the caller keeps nothing locked.
pub enum Picture {
    /// Rows top first, `width * 4` bytes each, RGBA, sRGB-encoded.
    Pixels {
        width: u32,
        height: u32,
        rgba: Arc<Vec<u8>>,
        alpha: Alpha,
    },
    /// A texture of rox's own that a window keeps drawing into.
    Texture(Texture),
}

/// A texture rox made, for a sender to copy each new frame out of. The handle is the caller's
/// own and the sender keeps it open while it reads.
#[cfg(windows)]
pub struct Texture {
    /// An NT handle to a `DXGI_FORMAT_B8G8R8A8_UNORM` texture with a keyed mutex: key 1 holds
    /// a frame not yet taken, and the sender gives it back with key 0. The sender tries the
    /// mutex with a zero timeout.
    pub handle: std::os::windows::io::OwnedHandle,
    pub width: u32,
    pub height: u32,
    /// Changes whenever the texture behind the handle does. A sender opens the new one then.
    pub generation: u64,
    /// The adapter that made it, `DXGI_ADAPTER_DESC1::AdapterLuid` low part first. The sender
    /// makes its device there.
    pub adapter_luid: [u8; 8],
    pub alpha: Alpha,
}

/// A surface rox draws each frame into, for a sender to offer as it is.
#[cfg(target_os = "macos")]
pub struct Texture {
    /// A global BGRA surface, bottom row first with straight alpha, which is how a Syphon
    /// client reads one. The sender never touches its pixels.
    pub surface: Surface,
    pub width: u32,
    pub height: u32,
    /// Changes whenever the surface does.
    pub generation: u64,
    /// Counts the frames drawn into the surface. The sender tells its clients when it moves.
    pub frames: Arc<std::sync::atomic::AtomicU64>,
}

/// A texture rox made, for a sender to copy from. There's none where there's no backend.
#[cfg(not(any(windows, target_os = "macos")))]
pub struct Texture {
    pub width: u32,
    pub height: u32,
    pub generation: u64,
    pub alpha: Alpha,
}

/// What a sender or a receiver is doing, for a status line.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Status {
    /// Started and has nothing yet: a sender with no picture, a receiver with no sender of
    /// that name.
    Waiting,
    /// Running, under the name other programs see.
    Live { name: String },
    /// Stopped, and why. A sender stops for good. A receiver whose device hung does too, since
    /// its thread is left behind, but one stopped by [`Error::OtherAdapter`] or
    /// [`Error::TooLarge`] keeps watching for another texture.
    Stopped(Error),
}

/// Senders other programs offer, kept current by a thread of its own.
pub struct Directory {
    inner: backend::Directory,
}

impl Directory {
    /// Starts watching. The list is empty until the first look.
    pub fn watch() -> Self {
        Self {
            inner: backend::Directory::watch(),
        }
    }

    /// The senders seen at the last look, sorted.
    pub fn senders(&self) -> Vec<SenderId> {
        self.inner.senders()
    }

    /// Goes up by one whenever the list changes, so a caller can repaint only then.
    pub fn generation(&self) -> u64 {
        self.inner.generation()
    }
}

/// rox's picture published under a name. Dropping it stops sending and takes the name out of
/// the list.
pub struct Sender {
    inner: backend::Sender,
}

impl Sender {
    /// Starts a sender. `name` is what rox asks for: when another sender holds it the
    /// protocol's own way of telling them apart applies (Spout appends `_1`, `_2`), and
    /// [`Status::Live`] says what was taken.
    pub fn start(name: &str) -> Result<Self, Error> {
        if name.is_empty() || name.len() > 255 || name.contains('\0') {
            return Err(Error::BadName);
        }
        Ok(Self {
            inner: backend::Sender::start(name)?,
        })
    }

    /// Hands over the next picture. A texture is handed over once and read from until another
    /// picture replaces it. Never blocks.
    pub fn publish(&self, picture: Picture) {
        self.inner.publish(picture);
    }

    pub fn status(&self) -> Status {
        self.inner.status()
    }

    /// Stops now rather than on drop.
    pub fn stop(self) {}
}

/// Another program's picture, copied into pixels rox owns.
pub struct Receiver {
    inner: backend::Receiver,
}

/// A received picture. Rows top first, RGBA, straight alpha as the sender wrote it.
pub struct Frame {
    pub width: u32,
    pub height: u32,
    pub rgba: Arc<Vec<u8>>,
    /// Goes up with each frame copied.
    pub serial: u64,
}

impl Receiver {
    /// Opens a sender by name on a thread and a device of the receiver's own, on the adapter
    /// `adapter_luid` names where it's given. The sender doesn't have to exist yet.
    pub fn open(id: &SenderId, adapter_luid: Option<[u8; 8]>) -> Result<Self, Error> {
        Ok(Self {
            inner: backend::Receiver::open(id, adapter_luid)?,
        })
    }

    /// The newest frame, when it's newer than `after`.
    pub fn frame(&self, after: u64) -> Option<Arc<Frame>> {
        self.inner.frame(after)
    }

    pub fn status(&self) -> Status {
        self.inner.status()
    }

    /// Stops now rather than on drop.
    pub fn stop(self) {}
}
