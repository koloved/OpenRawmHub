//! `CFG.MOUSE_PARAM (0x15)` payload.
//!
//! The layout is **confirmed** against `writeMouseConfig()` in the vendor web
//! bundle and the measured `SA-MH01` traffic. It is a self-describing block:
//! every variable-length section is prefixed by its element count, so the
//! parser never needs a fixed size.

use serde::{Deserialize, Serialize};

use crate::{Error, Result};

/// Number of DPI stages the firmware always expects.
pub const DPI_STAGES: usize = 8;

/// Battery table of the `SA-MH01`, ordered from full to empty.
pub const SA_MH01_BATTERY_LEVELS: [u16; 11] = [
    4100, 4020, 3900, 3790, 3720, 3670, 3630, 3610, 3560, 3480, 3200,
];

/// The full mouse parameter block.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct MouseParam {
    /// Active X CPI.
    pub cpi_x: u16,
    /// Active Y CPI, used only when [`Self::split_xy`] is set.
    pub cpi_y: u16,
    /// Whether X and Y are configured independently.
    pub split_xy: bool,
    /// Polling rate in Hz.
    pub polling_rate: u16,
    /// Lighting byte written alongside the parameters.
    pub light_byte: u8,
    /// The eight DPI stages; unused slots are zero.
    pub dpi_levels: [u32; DPI_STAGES],
    /// Active onboard slot.
    pub onboard: u8,
    /// Power mode index (`0` Office, `1` LP, `2` HP, `3` Gaming+).
    pub power_mode: u8,
    /// Lift-off distance index.
    pub lod: u8,
    /// Per-button debounce delays.
    pub key_delays: Vec<u8>,
    /// Motion Sync toggle.
    pub motion_sync: bool,
    /// Angle tuning value.
    pub angle_tuning: u8,
    /// Angle Snapping toggle.
    pub angle_snapping: bool,
    /// Ripple Control toggle.
    pub ripple_control: bool,
    /// Per-stage indicator colours, three bits each.
    pub level_colors: Vec<u8>,
    /// Transmitter output power, `0xFF` when the device does not report it.
    pub tx_output_power: u8,
    /// Battery voltage table, ordered from full to empty.
    pub battery_levels: Vec<u16>,
    /// Automatic transmitter power.
    pub auto_tx_power: u8,
    /// Onboard status flags.
    pub onboard_status: Vec<u8>,
    /// Glass Mode toggle.
    pub glass_mode: bool,
}

impl Default for MouseParam {
    fn default() -> Self {
        Self {
            cpi_x: 800,
            cpi_y: 800,
            split_xy: false,
            polling_rate: 1000,
            light_byte: 0,
            dpi_levels: [400, 800, 1600, 3200, 0, 0, 0, 0],
            onboard: 0,
            power_mode: 2,
            lod: 0,
            key_delays: vec![4; DPI_STAGES],
            motion_sync: true,
            angle_tuning: 0,
            angle_snapping: false,
            ripple_control: true,
            level_colors: vec![0; DPI_STAGES],
            tx_output_power: 0xFF,
            battery_levels: SA_MH01_BATTERY_LEVELS.to_vec(),
            auto_tx_power: 0,
            onboard_status: Vec::new(),
            glass_mode: false,
        }
    }
}

impl MouseParam {
    /// Builds a parameter block from the device information object.
    ///
    /// Used to write back the values the device reported, so a RAM-only write
    /// never changes anything the user did not ask for.
    #[must_use]
    pub fn from_info(info: &crate::info::DeviceInfo) -> Self {
        let mut param = Self::default();
        if let Some(cpi) = info.cpi {
            param.cpi_x = u16::try_from(cpi).unwrap_or(param.cpi_x);
            param.cpi_y = param.cpi_x;
        }
        if let Some(polling) = info.polling {
            param.polling_rate = u16::try_from(polling).unwrap_or(param.polling_rate);
        }
        if let Some(light) = info.light {
            param.light_byte = u8::try_from(light).unwrap_or(param.light_byte);
        }
        if info.cpi_levels.is_some() {
            param.dpi_levels = info.dpi_stages();
        }
        if let Some(onboard) = info.ob {
            param.onboard = u8::try_from(onboard).unwrap_or(param.onboard);
        }
        if let Some(power) = info.pm {
            param.power_mode = u8::try_from(power).unwrap_or(param.power_mode);
        }
        if let Some(lod) = info.lod {
            param.lod = u8::try_from(lod).unwrap_or(param.lod);
        }
        if let Some(delays) = &info.kd {
            param.key_delays = delays
                .iter()
                .filter_map(|delay| u8::try_from(*delay).ok())
                .collect();
        }
        if let Some(motion) = info.ms {
            param.motion_sync = motion != 0;
        }
        if let Some(tuning) = info.at {
            param.angle_tuning = u8::try_from(tuning).unwrap_or(param.angle_tuning);
        }
        if let Some(snapping) = info.as_ {
            param.angle_snapping = snapping != 0;
        }
        if let Some(ripple) = info.rctrl {
            param.ripple_control = ripple != 0;
        }
        if let Some(colours) = &info.cpi_level_colors {
            param.level_colors = colours
                .iter()
                .filter_map(|colour| u8::try_from(*colour).ok())
                .collect();
        }
        if let Some(power) = info.top {
            param.tx_output_power = u8::try_from(power).unwrap_or(param.tx_output_power);
        }
        if let Some(power) = info.atp {
            param.auto_tx_power = u8::try_from(power).unwrap_or(param.auto_tx_power);
        }
        if let Some(status) = &info.ocs {
            param.onboard_status = status
                .iter()
                .filter_map(|flag| u8::try_from(*flag).ok())
                .collect();
        }
        param
    }

    /// Returns `true` when X and Y differ and split mode is enabled.
    #[must_use]
    pub const fn uses_split_xy(&self) -> bool {
        self.split_xy && self.cpi_x != self.cpi_y
    }

    /// Serializes the block into its wire representation.
    #[must_use]
    pub fn to_bytes(&self) -> Vec<u8> {
        let split = self.uses_split_xy();
        let wide = self.dpi_levels.iter().any(|level| *level > 0xFFFF);
        let combined = u32::from(self.cpi_x) | (u32::from(self.cpi_y) << 16);

        let mut out = Vec::with_capacity(128);
        if split {
            out.extend_from_slice(&[0, 0]);
        } else {
            out.extend_from_slice(&self.cpi_x.to_le_bytes());
        }
        out.extend_from_slice(&self.polling_rate.to_le_bytes());
        out.push(self.light_byte);
        if wide {
            out.push(0);
        } else {
            out.push(DPI_STAGES as u8);
            for level in self.dpi_levels {
                out.extend_from_slice(&(level as u16).to_le_bytes());
            }
        }
        out.push(self.onboard);
        out.push(self.power_mode);
        if split {
            out.extend_from_slice(&combined.to_le_bytes());
        } else {
            out.extend_from_slice(&[0, 0, 0, 0]);
        }
        if wide {
            out.push(0);
        } else {
            out.push(DPI_STAGES as u8);
            for level in self.dpi_levels {
                out.extend_from_slice(&level.to_le_bytes());
            }
        }
        out.push(self.lod);
        out.push(self.key_delays.len() as u8);
        out.extend_from_slice(&self.key_delays);
        out.push(u8::from(self.motion_sync));
        out.push(self.angle_tuning);
        out.push(u8::from(self.angle_snapping));
        out.push(u8::from(self.ripple_control));
        out.push(self.level_colors.len() as u8);
        for colour in &self.level_colors {
            out.push(colour & 0x07);
        }
        out.push(self.tx_output_power);
        out.push(self.battery_levels.len() as u8);
        for level in &self.battery_levels {
            out.extend_from_slice(&level.to_le_bytes());
        }
        out.push(self.auto_tx_power);
        out.push(self.onboard_status.len() as u8);
        out.extend_from_slice(&self.onboard_status);
        out.push(u8::from(self.glass_mode));
        out
    }

    /// Parses the block from its wire representation.
    ///
    /// # Errors
    ///
    /// Returns [`Error::PayloadTooShort`] when the block ends early.
    pub fn from_bytes(bytes: &[u8]) -> Result<Self> {
        let mut cursor = Cursor::new(bytes);
        let first = cursor.u16()?;
        let polling_rate = cursor.u16()?;
        let light_byte = cursor.u8()?;
        let short_count = cursor.u8()?;
        let mut short_levels = [0u16; DPI_STAGES];
        if short_count > 0 {
            for slot in &mut short_levels {
                *slot = cursor.u16()?;
            }
        }
        let onboard = cursor.u8()?;
        let power_mode = cursor.u8()?;
        let combined = cursor.u32()?;
        let long_count = cursor.u8()?;
        let mut long_levels = [0u32; DPI_STAGES];
        if long_count > 0 {
            for slot in &mut long_levels {
                *slot = cursor.u32()?;
            }
        }
        let lod = cursor.u8()?;
        let delay_count = usize::from(cursor.u8()?);
        let key_delays = cursor.take(delay_count)?.to_vec();
        let motion_sync = cursor.u8()? != 0;
        let angle_tuning = cursor.u8()?;
        let angle_snapping = cursor.u8()? != 0;
        let ripple_control = cursor.u8()? != 0;
        let colour_count = usize::from(cursor.u8()?);
        let level_colors = cursor.take(colour_count)?.to_vec();
        let tx_output_power = cursor.u8()?;
        let battery_count = usize::from(cursor.u8()?);
        let mut battery_levels = Vec::with_capacity(battery_count);
        for _ in 0..battery_count {
            battery_levels.push(cursor.u16()?);
        }
        let auto_tx_power = cursor.u8()?;
        let status_count = usize::from(cursor.u8()?);
        let onboard_status = cursor.take(status_count)?.to_vec();
        let glass_mode = cursor.u8()? != 0;

        let split_xy = first == 0 && combined != 0;
        let (cpi_x, cpi_y) = if split_xy {
            ((combined & 0xFFFF) as u16, (combined >> 16) as u16)
        } else {
            (first, first)
        };
        let dpi_levels = if long_count == 0 {
            let mut levels = [0u32; DPI_STAGES];
            for (slot, value) in levels.iter_mut().zip(short_levels) {
                *slot = u32::from(value);
            }
            levels
        } else {
            long_levels
        };

        Ok(Self {
            cpi_x,
            cpi_y,
            split_xy,
            polling_rate,
            light_byte,
            dpi_levels,
            onboard,
            power_mode,
            lod,
            key_delays,
            motion_sync,
            angle_tuning,
            angle_snapping,
            ripple_control,
            level_colors,
            tx_output_power,
            battery_levels,
            auto_tx_power,
            onboard_status,
            glass_mode,
        })
    }
}

struct Cursor<'a> {
    data: &'a [u8],
    position: usize,
}

impl<'a> Cursor<'a> {
    const fn new(data: &'a [u8]) -> Self {
        Self { data, position: 0 }
    }

    fn take(&mut self, count: usize) -> Result<&'a [u8]> {
        let end = self.position + count;
        let slice = self
            .data
            .get(self.position..end)
            .ok_or(Error::PayloadTooShort {
                expected: end,
                actual: self.data.len(),
            })?;
        self.position = end;
        Ok(slice)
    }

    fn u8(&mut self) -> Result<u8> {
        Ok(self.take(1)?[0])
    }

    fn u16(&mut self) -> Result<u16> {
        let bytes = self.take(2)?;
        Ok(u16::from_le_bytes([bytes[0], bytes[1]]))
    }

    fn u32(&mut self) -> Result<u32> {
        let bytes = self.take(4)?;
        Ok(u32::from_le_bytes([bytes[0], bytes[1], bytes[2], bytes[3]]))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn default_round_trips() {
        let param = MouseParam::default();
        let bytes = param.to_bytes();
        assert_eq!(MouseParam::from_bytes(&bytes).expect("parses"), param);
    }

    #[test]
    fn split_xy_round_trips() {
        let param = MouseParam {
            cpi_x: 3200,
            cpi_y: 1600,
            split_xy: true,
            ..MouseParam::default()
        };
        let decoded = MouseParam::from_bytes(&param.to_bytes()).expect("parses");
        assert_eq!(decoded, param);
        assert!(decoded.uses_split_xy());
    }

    #[test]
    fn wide_levels_use_the_32_bit_table() {
        let param = MouseParam {
            dpi_levels: [50_000, 800, 1600, 3200, 0, 0, 0, 0],
            ..MouseParam::default()
        };
        let bytes = param.to_bytes();
        let decoded = MouseParam::from_bytes(&bytes).expect("parses");
        assert_eq!(decoded.dpi_levels, param.dpi_levels);
    }

    #[test]
    fn layout_matches_the_vendor_offsets() {
        let param = MouseParam::default();
        let bytes = param.to_bytes();
        assert_eq!(&bytes[0..2], &800u16.to_le_bytes());
        assert_eq!(&bytes[2..4], &1000u16.to_le_bytes());
        assert_eq!(bytes[4], 0);
        assert_eq!(bytes[5], DPI_STAGES as u8);
        assert_eq!(&bytes[6..8], &400u16.to_le_bytes());
        assert_eq!(bytes[22], 0);
        assert_eq!(bytes[23], 2);
        assert_eq!(&bytes[24..28], &[0, 0, 0, 0]);
        assert_eq!(bytes[28], DPI_STAGES as u8);
        assert_eq!(bytes[61], 0);
        assert_eq!(bytes[62], DPI_STAGES as u8);
    }

    #[test]
    fn short_payload_is_rejected() {
        assert!(matches!(
            MouseParam::from_bytes(&[0u8; 10]),
            Err(Error::PayloadTooShort { .. })
        ));
    }
}
