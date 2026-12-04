//! `HS` keyboard transport and the `0xF5` firmware handshake.
//!
//! Keyboard frames are fixed 32-byte reports that do **not** use the standard
//! `CMD` envelope. Only the handshake and the frame shape are implemented in
//! v1; advanced keymap commands are deferred until their packet formats are
//! confirmed against `RAWM HUBv3.0 beta.exe` (see `docs/protocol/keyboards-hs.md`).

use std::fmt;

use serde::{Deserialize, Serialize};

use crate::{Error, Result};

/// Length of an `HS` report in bytes.
pub const HS_REPORT_LEN: usize = 32;

/// Command byte of the firmware version handshake (`IQ_GET_SOFT_DRV_VER`).
pub const HS_HANDSHAKE: u8 = 0xF5;

/// A decoded firmware version.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
pub struct FirmwareVersion {
    /// Major version.
    pub major: u8,
    /// Minor version.
    pub minor: u8,
    /// Patch version.
    pub patch: u8,
}

impl fmt::Display for FirmwareVersion {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(formatter, "{}.{}.{}", self.major, self.minor, self.patch)
    }
}

/// A fixed-size `HS` keyboard report.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct HsFrame {
    /// Raw report bytes.
    pub bytes: [u8; HS_REPORT_LEN],
}

impl HsFrame {
    /// Builds the `0xF5` firmware version handshake.
    #[must_use]
    pub const fn handshake() -> Self {
        let mut bytes = [0u8; HS_REPORT_LEN];
        bytes[0] = HS_HANDSHAKE;
        Self { bytes }
    }

    /// Wraps a raw report.
    ///
    /// # Errors
    ///
    /// Returns [`Error::PayloadTooShort`] when fewer than [`HS_REPORT_LEN`]
    /// bytes are supplied.
    pub fn from_slice(bytes: &[u8]) -> Result<Self> {
        if bytes.len() < HS_REPORT_LEN {
            return Err(Error::PayloadTooShort {
                expected: HS_REPORT_LEN,
                actual: bytes.len(),
            });
        }
        let mut report = [0u8; HS_REPORT_LEN];
        report.copy_from_slice(&bytes[..HS_REPORT_LEN]);
        Ok(Self { bytes: report })
    }

    /// Returns the command byte of the report.
    #[must_use]
    pub const fn command(&self) -> u8 {
        self.bytes[0]
    }

    /// Returns `true` when the report is a firmware version handshake reply.
    #[must_use]
    pub const fn is_handshake(&self) -> bool {
        self.bytes[0] == HS_HANDSHAKE
    }

    /// Extracts the firmware version from a handshake reply.
    #[must_use]
    pub const fn firmware_version(&self) -> Option<FirmwareVersion> {
        if !self.is_handshake() {
            return None;
        }
        Some(FirmwareVersion {
            major: self.bytes[1],
            minor: self.bytes[2],
            patch: self.bytes[3],
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn handshake_frame_shape() {
        let frame = HsFrame::handshake();
        assert_eq!(frame.bytes.len(), HS_REPORT_LEN);
        assert_eq!(frame.command(), HS_HANDSHAKE);
        assert!(frame.is_handshake());
        assert_eq!(
            frame.firmware_version(),
            Some(FirmwareVersion {
                major: 0,
                minor: 0,
                patch: 0
            })
        );
    }

    #[test]
    fn firmware_version_is_decoded() {
        let mut bytes = [0u8; HS_REPORT_LEN];
        bytes[0] = HS_HANDSHAKE;
        bytes[1] = 1;
        bytes[2] = 2;
        bytes[3] = 3;
        let frame = HsFrame::from_slice(&bytes).expect("valid");
        assert_eq!(
            frame.firmware_version(),
            Some(FirmwareVersion {
                major: 1,
                minor: 2,
                patch: 3
            })
        );
        assert_eq!(
            frame.firmware_version().expect("version").to_string(),
            "1.2.3"
        );
    }

    #[test]
    fn short_report_is_rejected() {
        assert!(matches!(
            HsFrame::from_slice(&[0u8; 8]),
            Err(Error::PayloadTooShort { .. })
        ));
    }
}
