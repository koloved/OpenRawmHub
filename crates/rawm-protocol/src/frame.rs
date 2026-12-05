//! Frame encoding and HID report chunking.
//!
//! A frame is a two-byte header followed by the payload:
//!
//! ```text
//! byte 0: ((length >> 4) & 0xF0) | (command & 0x0F)
//! byte 1:   length & 0xFF
//! byte 2.. length: payload
//! ```
//!
//! `length` counts the whole frame, header included, and is limited to 12 bits
//! (`0x002..=0xFFF`). The command therefore occupies the low nibble of the
//! first byte and the top four bits of the length occupy the high nibble.
//!
//! A frame is then carried by one or more HID reports:
//!
//! ```text
//! [0xC0 | channel]?    optional 2.4G receiver route (0..=63)
//!  0x80 | chunk_len    chunk length, 1..=63
//!  chunk               up to report_len - 1 - prefix bytes
//! ```
//!
//! Both layouts are **confirmed** against the vendor bundle and the measured
//! `SA-MH01` traffic; see `docs/protocol/framing.md`.

use crate::cmd::Cmd;
use crate::{Error, Result};

/// Mask extracting the command from the first header byte.
pub const CMD_MASK: u8 = 0x0F;

/// Mask extracting the high length bits from the first header byte.
pub const LEN_HI_MASK: u8 = 0xF0;

/// Largest frame that fits into the 12-bit length field.
pub const MAX_FRAME_LEN: usize = 0x0FFF;

/// Marker bit of a chunk length byte.
pub const CHUNK_FLAG: u8 = 0x80;

/// Marker bits of a receiver channel route byte.
pub const CHANNEL_FLAG: u8 = 0xC0;

/// Mask extracting the channel number from a route byte.
pub const CHANNEL_MASK: u8 = 0x3F;

/// Largest chunk that fits into a chunk length byte.
pub const MAX_CHUNK_LEN: usize = 0x3F;

/// A single decoded protocol frame.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Frame {
    /// Command byte.
    pub cmd: Cmd,
    /// Command payload, excluding the two header bytes.
    pub payload: Vec<u8>,
}

impl Frame {
    /// Creates a frame.
    #[must_use]
    pub fn new(cmd: Cmd, payload: impl Into<Vec<u8>>) -> Self {
        Self {
            cmd,
            payload: payload.into(),
        }
    }

    /// Builds a `QUERY` request carrying the OS identifier and a timestamp.
    #[must_use]
    pub fn query(timestamp_seconds: u64) -> Self {
        let mut payload = vec![crate::cmd::OS_PC, 0, 0];
        payload.extend_from_slice(&timestamp_seconds.to_le_bytes()[..7]);
        Self::new(Cmd::Query, payload)
    }

    /// Builds a `CONFIG` write for a configuration block.
    #[must_use]
    pub fn config(cfg: crate::cmd::CfgId, data: &[u8]) -> Self {
        let mut payload = Vec::with_capacity(data.len() + 1);
        payload.push(cfg.as_u8());
        payload.extend_from_slice(data);
        Self::new(Cmd::Config, payload)
    }

    /// Builds an `ACTION` request carrying a 32-bit value.
    #[must_use]
    pub fn action(cfg: crate::cmd::CfgId, value: u32) -> Self {
        let mut payload = vec![cfg.as_u8()];
        payload.extend_from_slice(&value.to_le_bytes());
        Self::new(Cmd::Action, payload)
    }

    /// Builds `CFG.RESET (0x03)` to clear active RAM button overrides before re-upload.
    #[must_use]
    pub fn reset_keys() -> Self {
        Self::config(crate::cmd::CfgId::Reset, &[])
    }

    /// Builds `ACTION_SAVE_CONFIG_TO_FDS (0x34)` transaction begin for `slot`.
    #[must_use]
    pub fn save_config_start(slot: u8) -> Self {
        Self::action(
            crate::cmd::CfgId::SaveConfigToFds,
            0x0001 | (u32::from(slot) << 8),
        )
    }

    /// Builds `ACTION_SAVE_CONFIG_TO_FDS (0x34)` commit frame.
    #[must_use]
    pub fn save_config_commit(secondary: bool) -> Self {
        Self::action(
            crate::cmd::CfgId::SaveConfigToFds,
            if secondary { 0x0100 } else { 0x0000 },
        )
    }

    /// Returns the configuration identifier carried by the payload, if any.
    #[must_use]
    pub fn cfg_id(&self) -> Option<crate::cmd::CfgId> {
        self.payload
            .first()
            .copied()
            .and_then(crate::cmd::CfgId::from_u8)
    }

    /// Returns the encoded length of the frame.
    #[must_use]
    pub fn encoded_len(&self) -> usize {
        self.payload.len() + 2
    }

    /// Encodes the frame into its wire representation.
    ///
    /// # Errors
    ///
    /// Returns [`Error::ChunkTooLong`] when the payload exceeds the 12-bit
    /// length field.
    pub fn encode(&self) -> Result<Vec<u8>> {
        let len = self.encoded_len();
        if len > MAX_FRAME_LEN {
            return Err(Error::ChunkTooLong {
                len,
                max: MAX_FRAME_LEN,
            });
        }
        let mut out = Vec::with_capacity(len);
        out.push((((len >> 4) as u8) & LEN_HI_MASK) | (self.cmd.as_u8() & CMD_MASK));
        out.push((len & 0xFF) as u8);
        out.extend_from_slice(&self.payload);
        Ok(out)
    }

    /// Decodes a frame from its wire representation.
    ///
    /// # Errors
    ///
    /// Returns [`Error::FrameTooShort`] for truncated input and
    /// [`Error::InvalidValue`] for a length below the two-byte header.
    pub fn decode(bytes: &[u8]) -> Result<Self> {
        if bytes.len() < 2 {
            return Err(Error::FrameTooShort(bytes.len()));
        }
        let len = (usize::from(bytes[0] & LEN_HI_MASK) << 4) | usize::from(bytes[1]);
        if len < 2 {
            return Err(Error::InvalidValue {
                field: "frame_len",
                value: i64::try_from(len).unwrap_or(-1),
            });
        }
        if bytes.len() < len {
            return Err(Error::FrameTooShort(bytes.len()));
        }
        Ok(Self {
            cmd: Cmd::from_u8(bytes[0]),
            payload: bytes[2..len].to_vec(),
        })
    }

    /// Wraps the encoded frame in a `CFG.CRC (0x24)` envelope.
    ///
    /// The device sets `crc: 1` in its information object when it expects every
    /// packet to carry a CRC-16/CCITT-FALSE checksum.
    ///
    /// # Errors
    ///
    /// Returns [`Error::ChunkTooLong`] when the wrapped frame exceeds the
    /// 12-bit length field.
    pub fn wrap_crc(&self) -> Result<Vec<u8>> {
        let packet = self.encode()?;
        let sum = crate::crc::crc16_ccitt_false(&packet);
        let total = packet.len() + 5;
        if total > MAX_FRAME_LEN {
            return Err(Error::ChunkTooLong {
                len: total,
                max: MAX_FRAME_LEN,
            });
        }
        let mut out = Vec::with_capacity(total);
        out.push((((total >> 4) as u8) & LEN_HI_MASK) | (Cmd::Config.as_u8() & CMD_MASK));
        out.push((total & 0xFF) as u8);
        out.push(crate::cmd::CfgId::Crc.as_u8());
        out.push((sum & 0xFF) as u8);
        out.push((sum >> 8) as u8);
        out.extend_from_slice(&packet);
        Ok(out)
    }

    /// Verifies and unwraps a `CFG.CRC (0x24)` payload starting immediately
    /// after the `0x24` identifier (`[crc_lo, crc_hi, ...inner_frame]`).
    ///
    /// # Errors
    ///
    /// Returns [`Error::PayloadTooShort`], [`Error::InvalidValue`] when the
    /// CRC mismatches, or inner [`Frame::decode`] errors.
    pub fn unwrap_crc_payload(data: &[u8]) -> Result<Self> {
        if data.len() < 4 {
            return Err(Error::PayloadTooShort {
                expected: 4,
                actual: data.len(),
            });
        }
        let expected = u16::from_le_bytes([data[0], data[1]]);
        let inner = &data[2..];
        let actual = crate::crc::crc16_ccitt_false(inner);
        if expected != actual {
            return Err(Error::InvalidValue {
                field: "crc16",
                value: i64::from(expected),
            });
        }
        Self::decode(inner)
    }

    /// Decodes a complete `CFG.CRC (0x24)` wire frame and extracts the inner frame.
    ///
    /// # Errors
    ///
    /// Returns [`Error::InvalidValue`] when the outer frame is not `CFG.CRC`
    /// or its checksum fails.
    pub fn decode_crc_wrapped(bytes: &[u8]) -> Result<Self> {
        let outer = Self::decode(bytes)?;
        if outer.cmd != Cmd::Config || outer.cfg_id() != Some(crate::cmd::CfgId::Crc) {
            return Err(Error::InvalidValue {
                field: "crc_wrapper_cmd",
                value: i64::from(outer.cmd.as_u8()),
            });
        }
        Self::unwrap_crc_payload(&outer.payload[1..])
    }
}

/// Splits a frame byte stream into HID reports.
///
/// Returns an empty vector when `report_len` cannot hold a single chunk.
#[must_use]
pub fn chunk_reports(body: &[u8], channel: Option<u8>, report_len: usize) -> Vec<Vec<u8>> {
    let prefix = usize::from(channel.is_some());
    let Some(max) = report_len.checked_sub(prefix + 1) else {
        return Vec::new();
    };
    if max == 0 {
        return Vec::new();
    }
    let mut reports = Vec::new();
    let mut offset = 0;
    while offset < body.len() {
        let end = (offset + max).min(body.len());
        let chunk = &body[offset..end];
        let mut report = vec![0u8; report_len];
        let mut index = 0;
        if let Some(channel) = channel {
            report[0] = CHANNEL_FLAG | (channel & CHANNEL_MASK);
            index = 1;
        }
        report[index] = CHUNK_FLAG | (chunk.len() as u8);
        report[index + 1..index + 1 + chunk.len()].copy_from_slice(chunk);
        reports.push(report);
        offset = end;
    }
    reports
}

/// Reassembles frames from a stream of inbound chunks.
#[derive(Debug, Default)]
pub struct Reassembler {
    buffer: Vec<u8>,
    strict: bool,
}

impl Reassembler {
    /// Creates an empty reassembler that validates every header.
    #[must_use]
    pub fn new() -> Self {
        Self {
            buffer: Vec::new(),
            strict: true,
        }
    }

    /// Creates an empty reassembler that trusts the stream.
    ///
    /// Used for host → device traffic, where a `CONFIG` block is far longer
    /// than the short echoes the strict scanner expects.
    #[must_use]
    pub fn lenient() -> Self {
        Self {
            buffer: Vec::new(),
            strict: false,
        }
    }

    /// Appends a chunk of the byte stream.
    pub fn push(&mut self, chunk: &[u8]) {
        self.buffer.extend_from_slice(chunk);
        if self.buffer.len() > 8192 {
            let keep = self.buffer.len() - 4096;
            self.buffer.drain(..keep);
        }
    }

    /// Returns the next complete frame, if one is buffered.
    pub fn next_frame(&mut self) -> Option<Frame> {
        loop {
            if self.buffer.len() < 2 {
                return None;
            }
            let cmd = self.buffer[0] & CMD_MASK;
            let len =
                (usize::from(self.buffer[0] & LEN_HI_MASK) << 4) | usize::from(self.buffer[1]);
            if self.strict && !plausible(cmd, len, &self.buffer) {
                self.buffer.remove(0);
                continue;
            }
            if !self.strict && !(3..=MAX_FRAME_LEN).contains(&len) {
                self.buffer.remove(0);
                continue;
            }
            if self.buffer.len() < len {
                return None;
            }
            let frame = Frame::decode(&self.buffer[..len]).ok()?;
            self.buffer.drain(..len);
            return Some(frame);
        }
    }

    /// Returns the number of buffered bytes.
    #[must_use]
    pub fn buffered(&self) -> usize {
        self.buffer.len()
    }

    /// Drops every buffered byte.
    pub fn clear(&mut self) {
        self.buffer.clear();
    }
}

/// Returns `true` when the two header bytes look like a real frame.
///
/// Inbound chunks carry a four-byte device header in front of the frame, so the
/// scanner has to skip bytes until a plausible header appears. The checks mirror
/// the vendor bundle: a known command, a sane length, and a payload that starts
/// the way that command requires.
fn plausible(cmd: u8, len: usize, buffer: &[u8]) -> bool {
    if !(3..=900).contains(&len) {
        return false;
    }
    match cmd {
        // QUERY_RESULT carries a JSON object or array.
        0x2 => matches!(buffer.get(2), Some(0x7B) | Some(0x5B)),
        // NOTIFY starts with a small event kind.
        0xB => buffer.get(2).is_some_and(|kind| *kind <= 0x30),
        // CONFIG, ACTION and PING are short.
        0x3 | 0x6 | 0xE => len <= 96,
        // QUERY is only ever sent by the host.
        0x1 => true,
        _ => false,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::cmd::CfgId;

    #[test]
    fn frame_round_trip() {
        let frame = Frame::config(CfgId::MouseParam, &[0xAA, 0xBB]);
        let encoded = frame.encode().expect("encodes");
        assert_eq!(encoded.len(), 5);
        assert_eq!(encoded[0], 0x03);
        assert_eq!(encoded[1], 0x05);
        assert_eq!(Frame::decode(&encoded).expect("decodes"), frame);
    }

    #[test]
    fn long_frame_uses_the_high_length_nibble() {
        let frame = Frame::new(Cmd::QueryResult, vec![0x7B; 300]);
        let encoded = frame.encode().expect("encodes");
        assert_eq!(encoded.len(), 302);
        assert_eq!(encoded[0] & LEN_HI_MASK, 0x10);
        assert_eq!(encoded[1], (302u16 & 0xFF) as u8);
        assert_eq!(Frame::decode(&encoded).expect("decodes"), frame);
    }

    #[test]
    fn query_payload_matches_the_vendor_layout() {
        let frame = Frame::query(0x0102_0304_0506_0708);
        assert_eq!(frame.payload.len(), 10);
        assert_eq!(frame.payload[0], crate::cmd::OS_PC);
        assert_eq!(
            &frame.payload[3..10],
            &[0x08, 0x07, 0x06, 0x05, 0x04, 0x03, 0x02]
        );
    }

    #[test]
    fn chunking_splits_and_reassembles() {
        let mut payload = vec![b'{'];
        payload.extend_from_slice(&[b' '; 198]);
        payload.push(b'}');
        let frame = Frame::new(Cmd::QueryResult, payload);
        let body = frame.encode().expect("encodes");
        let reports = chunk_reports(&body, None, 64);
        assert_eq!(reports.len(), 4);
        assert!(reports.iter().all(|report| report.len() == 64));
        assert_eq!(reports[0][0], 0x80 | 63);
        let mut reassembler = Reassembler::new();
        for report in &reports {
            let len = usize::from(report[0] & MAX_CHUNK_LEN as u8);
            reassembler.push(&report[1..1 + len]);
        }
        assert_eq!(reassembler.next_frame().expect("frame"), frame);
    }

    #[test]
    fn chunking_with_a_channel_prefixes_every_report() {
        let body = vec![0x55; 130];
        let reports = chunk_reports(&body, Some(0), 64);
        assert_eq!(reports.len(), 3);
        assert!(reports.iter().all(|report| report[0] == 0xC0));
        assert_eq!(reports[0][1], 0x80 | 62);
    }

    #[test]
    fn crc_wrap_and_unwrap_match_vendor_layout() {
        let inner = Frame::reset_keys();
        let inner_bytes = inner.encode().expect("encodes");
        assert_eq!(inner_bytes, vec![0x03, 0x03, 0x03]);
        let crc = crate::crc::crc16_ccitt_false(&inner_bytes).to_le_bytes();
        let wrapped = inner.wrap_crc().expect("wraps");
        assert_eq!(wrapped[0], 0x03);
        assert_eq!(wrapped[1], 0x08);
        assert_eq!(wrapped[2], CfgId::Crc.as_u8());
        assert_eq!(&wrapped[3..5], &crc);
        assert_eq!(&wrapped[5..8], &inner_bytes);
        let decoded = Frame::decode_crc_wrapped(&wrapped).expect("unwraps");
        assert_eq!(decoded, inner);

        let mut bad = wrapped.clone();
        bad[3] ^= 0x01;
        assert!(matches!(
            Frame::decode_crc_wrapped(&bad),
            Err(Error::InvalidValue { field: "crc16", .. })
        ));
    }

    #[test]
    fn onboard_fds_start_and_commit_frames() {
        let start = Frame::save_config_start(2).encode().expect("encodes");
        assert_eq!(start, vec![0x06, 0x07, 0x34, 0x01, 0x02, 0x00, 0x00]);
        let commit_primary = Frame::save_config_commit(false).encode().expect("encodes");
        assert_eq!(
            commit_primary,
            vec![0x06, 0x07, 0x34, 0x00, 0x00, 0x00, 0x00]
        );
        let commit_secondary = Frame::save_config_commit(true).encode().expect("encodes");
        assert_eq!(
            commit_secondary,
            vec![0x06, 0x07, 0x34, 0x00, 0x01, 0x00, 0x00]
        );
    }

    #[test]
    fn truncated_frame_is_rejected() {
        assert!(matches!(
            Frame::decode(&[0x03]),
            Err(Error::FrameTooShort(1))
        ));
        assert!(matches!(
            Frame::decode(&[0x03, 0x05, 0x15]),
            Err(Error::FrameTooShort(3))
        ));
    }
}
