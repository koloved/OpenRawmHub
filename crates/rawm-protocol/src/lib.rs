//! Pure, OS-independent implementation of the RAWM HID protocol.
//!
//! This crate deliberately has **no** OS, HID driver or UI dependencies. It
//! contains framing, CRC, the declarative device capability matrix and the
//! parsers/serializers for the configuration payloads documented in
//! `docs/protocol/`.
//!
//! Everything that could not be confirmed against the vendor binaries is
//! marked `inferred` in the module documentation and in `docs/protocol/`.

#![forbid(unsafe_code)]

pub mod buttons;
pub mod capability;
pub mod cmd;
pub mod color;
pub mod crc;
pub mod device;
pub mod error;
pub mod frame;
pub mod info;
pub mod keyboard;
pub mod macros;
pub mod mouse;
pub mod notify;
pub mod report;

pub use error::{Error, Result};
