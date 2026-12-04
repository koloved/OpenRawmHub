//! `CFG.MOUSE_PARAM (0x15)` payload.
//!
//! The byte layout below is a **documented, round-trip-tested model** of the
//! parameter block. Field offsets are recorded in
//! `docs/protocol/mouse-param.md`; fields whose exact vendor offset could not
//! be confirmed are marked `inferred` there.

use serde::{Deserialize, Serialize};

use crate::capability::{Lod, PowerMode};
use crate::color::Rgb;
use crate::{Error, Result};

/// Size of the `MOUSE_PARAM` block in bytes.
///
/// The block must fit into a single chunk together with the configuration
/// identifier: `1 (command) + 1 (identifier) + 60 = 62 <= 63`.
pub const MOUSE_PARAM_LEN: usize = 60;

/// Number of configurable DPI stages.
pub const DPI_STAGES: usize = 8;

/// Byte offsets inside the `MOUSE_PARAM` block.
pub mod offsets {
    /// Active X DPI (`u16` little-endian).
    pub const DPI_X: usize = 0;
    /// Active Y DPI (`u16` little-endian).
    pub const DPI_Y: usize = 2;
    /// Eight DPI stages (`u16` little-endian each).
    pub const DPI_STAGES: usize = 4;
    /// Eight per-stage colours (three bytes each).
    pub const DPI_COLORS: usize = 20;
    /// Polling rate in Hz (`u16` little-endian).
    pub const POLLING_RATE: usize = 44;
    /// Power mode (`u8`).
    pub const POWER_MODE: usize = 46;
    /// Lift-off distance (`u8`).
    pub const LOD: usize = 47;
    /// Key debounce delay (`u8`).
    pub const KEY_DELAY: usize = 48;
    /// Sensor toggle bitfield (`u8`).
    pub const FLAGS: usize = 49;
    /// Angle tuning (`u8`).
    pub const ANGLE_TUNING: usize = 50;
    /// Sleep timer in seconds (`u16` little-endian).
    pub const SLEEP_TIME: usize = 52;
    /// Onboard status flags (`u8`).
    pub const ONBOARD_STATUS: usize = 54;
}

/// Bit of [`offsets::FLAGS`] enabling Motion Sync.
pub const FLAG_MOTION_SYNC: u8 = 1 << 0;
/// Bit of [`offsets::FLAGS`] enabling Angle Snapping.
pub const FLAG_ANGLE_SNAPPING: u8 = 1 << 1;
/// Bit of [`offsets::FLAGS`] enabling Ripple Control.
pub const FLAG_RIPPLE_CONTROL: u8 = 1 << 2;
/// Bit of [`offsets::FLAGS`] enabling Glass Mode.
pub const FLAG_GLASS_MODE: u8 = 1 << 3;

/// The full mouse parameter block.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct MouseParam {
    /// Active X DPI.
    pub dpi_x: u16,
    /// Active Y DPI.
    pub dpi_y: u16,
    /// The eight configurable DPI stages.
    pub dpi_stages: [u16; DPI_STAGES],
    /// Per-stage indicator colours.
    pub dpi_colors: [Rgb; DPI_STAGES],
    /// Polling rate in Hz.
    pub polling_rate: u16,
    /// Wireless power mode.
    pub power_mode: PowerMode,
    /// Lift-off distance.
    pub lod: Lod,
    /// Key debounce delay.
    pub key_delay: u8,
    /// Motion Sync toggle.
    pub motion_sync: bool,
    /// Angle Snapping toggle.
    pub angle_snapping: bool,
    /// Ripple Control toggle.
    pub ripple_control: bool,
    /// Glass Mode toggle.
    pub glass_mode: bool,
    /// Angle tuning value.
    pub angle_tuning: u8,
    /// Sleep timer in seconds.
    pub sleep_time: u16,
    /// Onboard status flags reported by the device.
    pub onboard_status: u8,
}

impl Default for MouseParam {
    fn default() -> Self {
        Self {
            dpi_x: 800,
            dpi_y: 800,
            dpi_stages: [400, 800, 1200, 1600, 2400, 3200, 6400, 12_800],
            dpi_colors: [
                Rgb::new(0xFF, 0x00, 0x00),
                Rgb::new(0x00, 0xFF, 0x00),
                Rgb::new(0x00, 0x80, 0xFF),
                Rgb::new(0xFF, 0xFF, 0x00),
                Rgb::new(0xFF, 0x00, 0xFF),
                Rgb::new(0x00, 0xFF, 0xFF),
                Rgb::new(0xFF, 0xFF, 0xFF),
                Rgb::new(0x80, 0x00, 0xFF),
            ],
            polling_rate: 1000,
            power_mode: PowerMode::Hp,
            lod: Lod::Low,
            key_delay: 4,
            motion_sync: true,
            angle_snapping: false,
            ripple_control: true,
            glass_mode: false,
            angle_tuning: 0,
            sleep_time: 300,
            onboard_status: 0,
        }
    }
}

impl MouseParam {
    /// Serializes the block into its 64-byte wire representation.
    #[must_use]
    pub fn to_bytes(self) -> [u8; MOUSE_PARAM_LEN] {
        let mut out = [0u8; MOUSE_PARAM_LEN];
        out[offsets::DPI_X..offsets::DPI_X + 2].copy_from_slice(&self.dpi_x.to_le_bytes());
        out[offsets::DPI_Y..offsets::DPI_Y + 2].copy_from_slice(&self.dpi_y.to_le_bytes());
        for (index, stage) in self.dpi_stages.iter().enumerate() {
            let offset = offsets::DPI_STAGES + index * 2;
            out[offset..offset + 2].copy_from_slice(&stage.to_le_bytes());
        }
        for (index, colour) in self.dpi_colors.iter().enumerate() {
            let offset = offsets::DPI_COLORS + index * 3;
            out[offset] = colour.r;
            out[offset + 1] = colour.g;
            out[offset + 2] = colour.b;
        }
        out[offsets::POLLING_RATE..offsets::POLLING_RATE + 2]
            .copy_from_slice(&self.polling_rate.to_le_bytes());
        out[offsets::POWER_MODE] = self.power_mode.as_u8();
        out[offsets::LOD] = self.lod.as_u8();
        out[offsets::KEY_DELAY] = self.key_delay;
        let mut flags = 0u8;
        if self.motion_sync {
            flags |= FLAG_MOTION_SYNC;
        }
        if self.angle_snapping {
            flags |= FLAG_ANGLE_SNAPPING;
        }
        if self.ripple_control {
            flags |= FLAG_RIPPLE_CONTROL;
        }
        if self.glass_mode {
            flags |= FLAG_GLASS_MODE;
        }
        out[offsets::FLAGS] = flags;
        out[offsets::ANGLE_TUNING] = self.angle_tuning;
        out[offsets::SLEEP_TIME..offsets::SLEEP_TIME + 2]
            .copy_from_slice(&self.sleep_time.to_le_bytes());
        out[offsets::ONBOARD_STATUS] = self.onboard_status;
        out
    }

    /// Parses the block from its wire representation.
    ///
    /// # Errors
    ///
    /// Returns [`Error::PayloadTooShort`] when fewer than
    /// [`MOUSE_PARAM_LEN`] bytes are available and [`Error::InvalidValue`]
    /// when an enumerated field carries an unknown value.
    pub fn from_bytes(bytes: &[u8]) -> Result<Self> {
        if bytes.len() < MOUSE_PARAM_LEN {
            return Err(Error::PayloadTooShort {
                expected: MOUSE_PARAM_LEN,
                actual: bytes.len(),
            });
        }
        let read_u16 = |offset: usize| u16::from_le_bytes([bytes[offset], bytes[offset + 1]]);
        let mut dpi_stages = [0u16; DPI_STAGES];
        for (index, stage) in dpi_stages.iter_mut().enumerate() {
            *stage = read_u16(offsets::DPI_STAGES + index * 2);
        }
        let mut dpi_colors = [Rgb::BLACK; DPI_STAGES];
        for (index, colour) in dpi_colors.iter_mut().enumerate() {
            let offset = offsets::DPI_COLORS + index * 3;
            *colour = Rgb::new(bytes[offset], bytes[offset + 1], bytes[offset + 2]);
        }
        let flags = bytes[offsets::FLAGS];
        Ok(Self {
            dpi_x: read_u16(offsets::DPI_X),
            dpi_y: read_u16(offsets::DPI_Y),
            dpi_stages,
            dpi_colors,
            polling_rate: read_u16(offsets::POLLING_RATE),
            power_mode: PowerMode::from_u8(bytes[offsets::POWER_MODE]).ok_or(
                Error::InvalidValue {
                    field: "power_mode",
                    value: i64::from(bytes[offsets::POWER_MODE]),
                },
            )?,
            lod: Lod::from_u8(bytes[offsets::LOD]).ok_or(Error::InvalidValue {
                field: "lod",
                value: i64::from(bytes[offsets::LOD]),
            })?,
            key_delay: bytes[offsets::KEY_DELAY],
            motion_sync: flags & FLAG_MOTION_SYNC != 0,
            angle_snapping: flags & FLAG_ANGLE_SNAPPING != 0,
            ripple_control: flags & FLAG_RIPPLE_CONTROL != 0,
            glass_mode: flags & FLAG_GLASS_MODE != 0,
            angle_tuning: bytes[offsets::ANGLE_TUNING],
            sleep_time: read_u16(offsets::SLEEP_TIME),
            onboard_status: bytes[offsets::ONBOARD_STATUS],
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn default_round_trips() {
        let param = MouseParam::default();
        let bytes = param.to_bytes();
        assert_eq!(bytes.len(), MOUSE_PARAM_LEN);
        assert_eq!(MouseParam::from_bytes(&bytes).expect("parses"), param);
    }

    #[test]
    fn every_field_survives_a_round_trip() {
        let param = MouseParam {
            dpi_x: 3200,
            dpi_y: 1600,
            dpi_stages: [100, 200, 300, 400, 500, 600, 700, 800],
            dpi_colors: [Rgb::new(1, 2, 3); DPI_STAGES],
            polling_rate: 500,
            power_mode: PowerMode::GamingPlus,
            lod: Lod::High,
            key_delay: 12,
            motion_sync: false,
            angle_snapping: true,
            ripple_control: false,
            glass_mode: true,
            angle_tuning: 7,
            sleep_time: 900,
            onboard_status: 0b1010_0101,
        };
        let decoded = MouseParam::from_bytes(&param.to_bytes()).expect("parses");
        assert_eq!(decoded, param);
    }

    #[test]
    fn short_payload_is_rejected() {
        assert!(matches!(
            MouseParam::from_bytes(&[0u8; 10]),
            Err(Error::PayloadTooShort { .. })
        ));
    }

    #[test]
    fn unknown_enum_values_are_rejected() {
        let mut bytes = MouseParam::default().to_bytes();
        bytes[offsets::POWER_MODE] = 0x7F;
        assert!(matches!(
            MouseParam::from_bytes(&bytes),
            Err(Error::InvalidValue {
                field: "power_mode",
                ..
            })
        ));
    }
}
