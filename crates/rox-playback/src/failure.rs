//! Why a local track wouldn't play, kept apart from the error's own text so the UI can say it plainly.

use std::fmt;
use std::io;
use std::path::PathBuf;

/// Three unreadable local tracks in a row stop playback on the third.
pub const RUN_STOPS_AT: usize = 3;

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Why {
    Missing,
    Unreachable,
    Denied,
    Unsupported,
    Damaged,
    /// Anything else, as the error put it.
    Other(String),
}

impl Why {
    pub fn of_io(e: &io::Error) -> Why {
        use io::ErrorKind::*;

        match e.kind() {
            NotFound => Why::Missing,
            PermissionDenied => Why::Denied,
            NotConnected
            | TimedOut
            | StaleNetworkFileHandle
            | HostUnreachable
            | NetworkUnreachable
            | NetworkDown => Why::Unreachable,
            UnexpectedEof | InvalidData => Why::Damaged,
            _ => Why::Other(e.to_string()),
        }
    }

    pub fn of_decode(e: &symphonia::core::errors::Error) -> Why {
        use symphonia::core::errors::Error;

        match e {
            Error::IoError(io) => match Why::of_io(io) {
                Why::Other(_) => Why::Other(e.to_string()),
                why => why,
            },
            Error::Unsupported(_) => Why::Unsupported,
            Error::DecodeError(_) | Error::SeekError(_) => Why::Damaged,
            _ => Why::Other(e.to_string()),
        }
    }

    /// Only a file that couldn't be reached at all says anything about its folder. One that
    /// opened and then wouldn't decode was there to read.
    pub fn asks_after_the_folder(&self) -> bool {
        matches!(self, Why::Missing | Why::Unreachable | Why::Other(_))
    }
}

/// A failed open: the reason for the UI, and the error's text for the log and for streams.
#[derive(Clone, Debug)]
pub struct OpenError {
    pub why: Why,
    pub detail: String,
}

impl OpenError {
    pub fn io(e: io::Error) -> OpenError {
        OpenError {
            why: Why::of_io(&e),
            detail: e.to_string(),
        }
    }

    pub fn decode(stage: &str, e: symphonia::core::errors::Error) -> OpenError {
        OpenError {
            why: Why::of_decode(&e),
            detail: format!("{stage}: {e}"),
        }
    }

    pub fn unsupported(detail: impl Into<String>) -> OpenError {
        OpenError {
            why: Why::Unsupported,
            detail: detail.into(),
        }
    }
}

impl fmt::Display for OpenError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.detail)
    }
}

impl From<String> for OpenError {
    fn from(detail: String) -> OpenError {
        OpenError {
            why: Why::Other(detail.clone()),
            detail,
        }
    }
}

impl From<&str> for OpenError {
    fn from(detail: &str) -> OpenError {
        OpenError::from(detail.to_string())
    }
}

impl From<OpenError> for String {
    fn from(e: OpenError) -> String {
        e.detail
    }
}

/// A local track that wouldn't play, as the UI hears of it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Failure {
    /// Skipped, and playback went on to the next track.
    Skipped { track: String, why: Why },
    /// The last of [`RUN_STOPS_AT`] unreadable tracks in a row, stopped on.
    Run {
        count: usize,
        track: String,
        why: Why,
    },
    /// The library folder the track lives under is gone or empty, so playback stopped on the
    /// track instead of failing down the rest of the queue.
    Folder { root: PathBuf, track: String },
}
