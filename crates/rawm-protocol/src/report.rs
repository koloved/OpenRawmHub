//! Wired status report (`0x52`) layout.
//!
//! A wired device answers with a report whose first byte is `0x52`, followed by
//! an 18-byte header and a 29-byte trailer. The split is documented in
//! `docs/protocol/framing.md` and marked `inferred` where the vendor binary did
//! not confirm it.

use crate::{Error, Result};

/// Report identifier of a wired status report.
pub const WIRED_REPORT_ID: u8 = 0x52;

/// Length of the fixed header that follows the report identifier.
pub const WIRED_HEADER_LEN: usize = 18;

/// Length of the fixed trailer at the end of the report.
pub const WIRED_TRAILER_LEN: usize = 29;

/// Smallest valid wired status report.
pub const WIRED_MIN_LEN: usize = 1 + WIRED_HEADER_LEN + WIRED_TRAILER_LEN;

/// A borrowed view over a wired status report.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct WiredReport<'a> {
    /// The 18-byte header.
    pub header: &'a [u8],
    /// The variable-length body between header and trailer.
    pub body: &'a [u8],
    /// The 29-byte trailer.
    pub trailer: &'a [u8],
}

impl<'a> WiredReport<'a> {
    /// Parses a wired status report.
    ///
    /// # Errors
    ///
    /// Returns [`Error::InvalidValue`] when the report identifier is wrong and
    /// [`Error::PayloadTooShort`] when the report is truncated.
    pub fn parse(bytes: &'a [u8]) -> Result<Self> {
        let (&id, rest) = bytes.split_first().ok_or(Error::PayloadTooShort {
            expected: WIRED_MIN_LEN,
            actual: 0,
        })?;
        if id != WIRED_REPORT_ID {
            return Err(Error::InvalidValue {
                field: "wired_report_id",
                value: i64::from(id),
            });
        }
        if rest.len() < WIRED_HEADER_LEN + WIRED_TRAILER_LEN {
            return Err(Error::PayloadTooShort {
                expected: WIRED_MIN_LEN,
                actual: bytes.len(),
            });
        }
        let (header, remainder) = rest.split_at(WIRED_HEADER_LEN);
        let (body, trailer) = remainder.split_at(remainder.len() - WIRED_TRAILER_LEN);
        Ok(Self {
            header,
            body,
            trailer,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_a_minimal_report() {
        let mut bytes = vec![WIRED_REPORT_ID];
        bytes.extend_from_slice(&[0xAA; WIRED_HEADER_LEN]);
        bytes.extend_from_slice(&[0xBB; WIRED_TRAILER_LEN]);
        let report = WiredReport::parse(&bytes).expect("parses");
        assert_eq!(report.header.len(), WIRED_HEADER_LEN);
        assert!(report.body.is_empty());
        assert_eq!(report.trailer.len(), WIRED_TRAILER_LEN);
    }

    #[test]
    fn body_is_the_middle_section() {
        let mut bytes = vec![WIRED_REPORT_ID];
        bytes.extend_from_slice(&[0x01; WIRED_HEADER_LEN]);
        bytes.extend_from_slice(&[0x02; 4]);
        bytes.extend_from_slice(&[0x03; WIRED_TRAILER_LEN]);
        let report = WiredReport::parse(&bytes).expect("parses");
        assert_eq!(report.body, &[0x02; 4]);
    }

    #[test]
    fn wrong_identifier_is_rejected() {
        assert!(matches!(
            WiredReport::parse(&[0x00; WIRED_MIN_LEN]),
            Err(Error::InvalidValue { .. })
        ));
    }

    #[test]
    fn truncated_report_is_rejected() {
        assert!(matches!(
            WiredReport::parse(&[WIRED_REPORT_ID, 0x00]),
            Err(Error::PayloadTooShort { .. })
        ));
    }
}
