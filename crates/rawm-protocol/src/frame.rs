//! Chunk framing and receiver channel routing.
//!
//! A frame is encoded as:
//!
//! ```text
//! [0xC0 | channel]?    optional receiver channel route (0..=63)
//!  0x80 | length       chunk length, including the command byte
//!  command              one of [`Cmd`]
//!  payload              `length - 1` bytes
//! ```
//!
//! The `0x80` marker keeps chunk lengths in `0x80..=0xBF`, so a leading byte in
//! `0xC0..=0xFF` is unambiguously a channel route. This split is *inferred*
//! from the vendor notes and is covered by round-trip tests.

use crate::cmd::Cmd;
use crate::{Error, Result};

/// Marker bit of the chunk length header.
pub const CHUNK_FLAG: u8 = 0x80;

/// Marker bits of a receiver channel route byte.
pub const CHANNEL_FLAG: u8 = 0xC0;

/// Mask extracting the channel number from a route byte.
pub const CHANNEL_MASK: u8 = 0x3F;

/// Largest chunk length that fits into the length header.
pub const MAX_CHUNK_LEN: usize = 0x3F;

/// A single decoded protocol frame.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Frame {
    /// Receiver channel when the frame is routed through a 2.4G dongle.
    pub channel: Option<u8>,
    /// Command byte.
    pub cmd: Cmd,
    /// Command payload, excluding the command byte itself.
    pub payload: Vec<u8>,
}

impl Frame {
    /// Creates a frame addressed directly to the device.
    #[must_use]
    pub fn new(cmd: Cmd, payload: impl Into<Vec<u8>>) -> Self {
        Self {
            channel: None,
            cmd,
            payload: payload.into(),
        }
    }

    /// Creates a frame routed through a 2.4G receiver channel.
    #[must_use]
    pub fn routed(channel: u8, cmd: Cmd, payload: impl Into<Vec<u8>>) -> Self {
        Self {
            channel: Some(channel),
            cmd,
            payload: payload.into(),
        }
    }

    /// Builds a `QUERY` request for a configuration block.
    #[must_use]
    pub fn query(channel: Option<u8>, cfg: crate::cmd::CfgId) -> Self {
        Self {
            channel,
            cmd: Cmd::Query,
            payload: vec![cfg.as_u8()],
        }
    }

    /// Builds a `CONFIG` write for a configuration block.
    #[must_use]
    pub fn config(channel: Option<u8>, cfg: crate::cmd::CfgId, data: &[u8]) -> Self {
        let mut payload = Vec::with_capacity(data.len() + 1);
        payload.push(cfg.as_u8());
        payload.extend_from_slice(data);
        Self {
            channel,
            cmd: Cmd::Config,
            payload,
        }
    }

    /// Builds an `ACTION` request for a configuration block.
    #[must_use]
    pub fn action(channel: Option<u8>, cfg: crate::cmd::CfgId) -> Self {
        Self {
            channel,
            cmd: Cmd::Action,
            payload: vec![cfg.as_u8()],
        }
    }

    /// Returns the configuration identifier carried by the payload, if any.
    #[must_use]
    pub fn cfg_id(&self) -> Option<crate::cmd::CfgId> {
        self.payload
            .first()
            .copied()
            .and_then(crate::cmd::CfgId::from_u8)
    }

    /// Encodes the frame into its wire representation.
    ///
    /// # Errors
    ///
    /// Returns [`Error::ChunkTooLong`] when the payload does not fit into a
    /// single chunk and [`Error::InvalidValue`] for a channel above 63.
    pub fn encode(&self) -> Result<Vec<u8>> {
        let len = 1 + self.payload.len();
        if len > MAX_CHUNK_LEN {
            return Err(Error::ChunkTooLong {
                len,
                max: MAX_CHUNK_LEN,
            });
        }
        let mut out = Vec::with_capacity(len + 2);
        if let Some(channel) = self.channel {
            if channel > CHANNEL_MASK {
                return Err(Error::InvalidValue {
                    field: "channel",
                    value: i64::from(channel),
                });
            }
            out.push(CHANNEL_FLAG | channel);
        }
        out.push(CHUNK_FLAG | len as u8);
        out.push(self.cmd.as_u8());
        out.extend_from_slice(&self.payload);
        Ok(out)
    }

    /// Decodes a frame from its wire representation.
    ///
    /// # Errors
    ///
    /// Returns [`Error::FrameTooShort`] for truncated input,
    /// [`Error::InvalidChunkHeader`] when the length marker is missing and
    /// [`Error::UnknownCommand`] for an unrecognised command byte.
    pub fn decode(bytes: &[u8]) -> Result<Self> {
        let mut index = 0;
        let mut channel = None;
        let first = *bytes.first().ok_or(Error::FrameTooShort(0))?;
        if first & CHANNEL_FLAG == CHANNEL_FLAG {
            channel = Some(first & CHANNEL_MASK);
            index += 1;
        }
        let header = *bytes.get(index).ok_or(Error::FrameTooShort(index))?;
        if header & CHUNK_FLAG == 0 {
            return Err(Error::InvalidChunkHeader(header));
        }
        let len = usize::from(header & MAX_CHUNK_LEN as u8);
        index += 1;
        if len == 0 {
            return Err(Error::FrameTooShort(index));
        }
        let body = bytes
            .get(index..index + len)
            .ok_or(Error::FrameTooShort(bytes.len()))?;
        let cmd = Cmd::from_u8(body[0]).ok_or(Error::UnknownCommand(body[0]))?;
        Ok(Self {
            channel,
            cmd,
            payload: body[1..].to_vec(),
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::cmd::CfgId;

    #[test]
    fn direct_frame_round_trip() {
        let frame = Frame::config(None, CfgId::MouseParam, &[0xAA, 0xBB]);
        let encoded = frame.encode().expect("encodes");
        assert_eq!(encoded[0], 0x80 | 4);
        assert_eq!(encoded[1], Cmd::Config.as_u8());
        assert_eq!(Frame::decode(&encoded).expect("decodes"), frame);
    }

    #[test]
    fn routed_frame_round_trip() {
        let frame = Frame::query(Some(0), CfgId::MouseParam);
        let encoded = frame.encode().expect("encodes");
        assert_eq!(encoded[0], 0xC0);
        assert_eq!(encoded[1], 0x80 | 2);
        let decoded = Frame::decode(&encoded).expect("decodes");
        assert_eq!(decoded.channel, Some(0));
        assert_eq!(decoded.cfg_id(), Some(CfgId::MouseParam));
    }

    #[test]
    fn channel_63_is_the_maximum() {
        let frame = Frame::query(Some(63), CfgId::Light);
        let encoded = frame.encode().expect("encodes");
        assert_eq!(encoded[0], 0xFF);
        assert_eq!(Frame::decode(&encoded).expect("decodes").channel, Some(63));
    }

    #[test]
    fn oversized_payload_is_rejected() {
        let frame = Frame::new(Cmd::Config, vec![0u8; MAX_CHUNK_LEN]);
        assert!(matches!(frame.encode(), Err(Error::ChunkTooLong { .. })));
    }

    #[test]
    fn truncated_input_is_rejected() {
        assert!(matches!(Frame::decode(&[]), Err(Error::FrameTooShort(0))));
        assert!(matches!(
            Frame::decode(&[0x80 | 4, 0x03, 0x15]),
            Err(Error::FrameTooShort(_))
        ));
    }

    #[test]
    fn missing_marker_is_rejected() {
        assert!(matches!(
            Frame::decode(&[0x04, 0x03]),
            Err(Error::InvalidChunkHeader(0x04))
        ));
    }

    #[test]
    fn unknown_command_is_rejected() {
        assert!(matches!(
            Frame::decode(&[0x80 | 1, 0x7F]),
            Err(Error::UnknownCommand(0x7F))
        ));
    }
}
