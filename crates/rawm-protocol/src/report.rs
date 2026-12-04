//! Inbound HID report envelopes.
//!
//! Three shapes are confirmed on hardware:
//!
//! * **Wired status report** — `[0x52][18-byte device header][stream][29-byte trailer]`.
//!   The header and the trailer are device status counters, not protocol data,
//!   and must be dropped or they land in the middle of a frame.
//! * **Chunked report** — `[0xC0|channel]?[0x80|length][chunk]`.
//! * **Buffer advertisement** — `[0x40]`, no payload.

/// Report identifier of a wired status report.
pub const WIRED_REPORT_ID: u8 = 0x52;

/// Length of the device header that follows the wired report identifier.
pub const WIRED_HEADER_LEN: usize = 18;

/// Length of the device trailer at the end of a wired report.
pub const WIRED_TRAILER_LEN: usize = 29;

/// Report identifier of the buffer-size advertisement.
pub const BUFFER_SIZE_REPORT_ID: u8 = 0x40;

/// A classified inbound report.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Inbound<'a> {
    /// A wired `0x52` report; the slice is the protocol byte stream.
    Wired(&'a [u8]),
    /// A chunked report; the slice is the chunk payload.
    Chunk {
        /// Receiver channel when the report was routed through a dongle.
        channel: Option<u8>,
        /// Chunk payload.
        data: &'a [u8],
    },
    /// A buffer-size advertisement with no payload.
    BufferSize,
    /// A report this build does not classify; the slice is the whole report.
    Unknown(&'a [u8]),
}

/// Classifies an inbound report.
#[must_use]
pub fn parse_report(report: &[u8]) -> Inbound<'_> {
    let mut offset = 0;
    let mut channel = None;
    if report.len() > 1 && (report[0] & crate::frame::CHANNEL_FLAG) == crate::frame::CHANNEL_FLAG {
        channel = Some(report[0] & crate::frame::CHANNEL_MASK);
        offset = 1;
    }
    let Some(&head) = report.get(offset) else {
        return Inbound::Unknown(report);
    };
    if head == WIRED_REPORT_ID {
        let start = offset + 1 + WIRED_HEADER_LEN;
        let end = if report.len() > start + WIRED_TRAILER_LEN {
            report.len() - WIRED_TRAILER_LEN
        } else {
            report.len()
        };
        if end <= start {
            return Inbound::Unknown(report);
        }
        return Inbound::Wired(&report[start..end]);
    }
    if head == BUFFER_SIZE_REPORT_ID {
        return Inbound::BufferSize;
    }
    if (head & crate::frame::CHANNEL_FLAG) == crate::frame::CHUNK_FLAG {
        let len = usize::from(head & crate::frame::MAX_CHUNK_LEN as u8);
        let start = offset + 1;
        let end = (start + len).min(report.len());
        return Inbound::Chunk {
            channel,
            data: &report[start..end],
        };
    }
    Inbound::Unknown(&report[offset..])
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn wired_report_drops_header_and_trailer() {
        let mut report = vec![WIRED_REPORT_ID];
        report.extend_from_slice(&[0xAA; WIRED_HEADER_LEN]);
        report.extend_from_slice(&[0x11, 0x22, 0x33]);
        report.extend_from_slice(&[0xBB; WIRED_TRAILER_LEN]);
        match parse_report(&report) {
            Inbound::Wired(stream) => assert_eq!(stream, &[0x11, 0x22, 0x33]),
            other => panic!("unexpected {other:?}"),
        }
    }

    #[test]
    fn chunked_report_is_extracted() {
        let mut report = vec![0x80 | 4];
        report.extend_from_slice(&[0x01, 0x02, 0x03, 0x04]);
        match parse_report(&report) {
            Inbound::Chunk { channel, data } => {
                assert_eq!(channel, None);
                assert_eq!(data, &[0x01, 0x02, 0x03, 0x04]);
            }
            other => panic!("unexpected {other:?}"),
        }
    }

    #[test]
    fn routed_chunk_reports_the_channel() {
        let mut report = vec![0xC0];
        report.push(0x80 | 2);
        report.extend_from_slice(&[0x09, 0x08]);
        match parse_report(&report) {
            Inbound::Chunk { channel, data } => {
                assert_eq!(channel, Some(0));
                assert_eq!(data, &[0x09, 0x08]);
            }
            other => panic!("unexpected {other:?}"),
        }
    }

    #[test]
    fn buffer_advertisement_is_recognised() {
        assert_eq!(parse_report(&[BUFFER_SIZE_REPORT_ID]), Inbound::BufferSize);
    }

    #[test]
    fn short_wired_report_is_unknown() {
        assert!(matches!(
            parse_report(&[WIRED_REPORT_ID, 0x00]),
            Inbound::Unknown(_)
        ));
    }
}
