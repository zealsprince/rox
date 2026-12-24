use std::{fmt, io};

#[derive(Debug)]
pub enum Error {
    Io(io::Error),
    NotApe,
    /// Times a thousand, so 3920 for 3.92.
    Version(u16),
    Unsupported(&'static str),
    /// The header contradicts itself or the file.
    Header(&'static str),
    /// The data ends too early.
    Truncated,
    /// A frame's data makes no sense.
    Frame,
    /// A frame decoded, but not to what was encoded.
    Checksum,
    TooLarge,
}

impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Error::Io(e) => e.fmt(f),
            Error::NotApe => f.write_str("not a Monkey's Audio file"),
            Error::Version(v) => write!(f, "made with version {}.{:02}", v / 1000, v % 1000 / 10),
            Error::Unsupported(what) | Error::Header(what) => f.write_str(what),
            Error::Truncated => f.write_str("the data ends too early"),
            Error::Frame => f.write_str("damaged frame"),
            Error::Checksum => f.write_str("a frame doesn't match its checksum"),
            Error::TooLarge => f.write_str("not enough memory for a frame"),
        }
    }
}

impl std::error::Error for Error {}

impl From<io::Error> for Error {
    fn from(e: io::Error) -> Self {
        match e.kind() {
            io::ErrorKind::UnexpectedEof => Error::Truncated,
            _ => Error::Io(e),
        }
    }
}
