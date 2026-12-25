//! Monkey's Audio (`.ape`) without unsafe code: the header, and the frames one at a time.
//!
//! A port of ape-codec and of the official SDK, both BSD-3 (see LICENSE). It reads versions 3.93 to
//! 3.99 of the format at every compression level: 8 to 32-bit integers, 32-bit floats, 1 to 32
//! channels. Every encoder since 2004 writes 3.99. Tags are only skipped.
//!
//! A frame is long, up to 27 seconds of CD audio, and nothing in it can be decoded before what
//! precedes it. So [`Frame::decode_to`] goes as far as it's told and picks up from there later,
//! which lets a player spread the work.
//!
//! Files are untrusted: whatever they hold, this returns samples or an error and never panics.

#![forbid(unsafe_code)]

mod channels;
mod checksum;
mod error;
mod filter;
mod frame;
mod header;
mod predictor;
mod range;

pub use error::Error;
pub use frame::Frame;
pub use header::{Format, Info, Level, Span};

#[cfg(test)]
mod tests;
