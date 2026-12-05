//! Command and configuration identifiers of the RAWM `CMD` protocol.
//!
//! Confirmed against the vendor web bundle (`RAWM HUBv3.0 beta`, `main.js` /
//! `static/js`) and the measured `SA-MH01` captures recorded in
//! `docs/protocol/framing.md`.

/// Top-level command carried in the low nibble of the frame header.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Cmd {
    /// Host asks the device for its information block.
    Query,
    /// Device answers a [`Cmd::Query`].
    QueryResult,
    /// Host writes a configuration block.
    Config,
    /// Host triggers a device action.
    Action,
    /// Device pushes an unsolicited status update.
    Notify,
    /// Keep-alive probe.
    Ping,
    /// A command this build does not name.
    Other(u8),
}

impl Cmd {
    /// Returns the four-bit wire value.
    #[must_use]
    pub const fn as_u8(self) -> u8 {
        match self {
            Self::Query => 0x1,
            Self::QueryResult => 0x2,
            Self::Config => 0x3,
            Self::Action => 0x6,
            Self::Notify => 0xB,
            Self::Ping => 0xE,
            Self::Other(value) => value & 0x0F,
        }
    }

    /// Parses the four-bit wire value.
    #[must_use]
    pub const fn from_u8(value: u8) -> Self {
        match value & 0x0F {
            0x1 => Self::Query,
            0x2 => Self::QueryResult,
            0x3 => Self::Config,
            0x6 => Self::Action,
            0xB => Self::Notify,
            0xE => Self::Ping,
            other => Self::Other(other),
        }
    }

    /// Returns `true` for commands the host sends to the device.
    #[must_use]
    pub const fn is_request(self) -> bool {
        matches!(self, Self::Query | Self::Config | Self::Action | Self::Ping)
    }
}

/// Configuration block identifier carried as the first payload byte.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
#[repr(u8)]
pub enum CfgId {
    /// Reset active key assignments in RAM prior to uploading a key table.
    Reset = 0x03,
    /// Multi-step key/mouse macro definition (`0x05`).
    Macro = 0x05,
    /// Lighting mode and colour.
    Light = 0x12,
    /// DPI, polling rate, LOD, sensor toggles and power settings.
    MouseParam = 0x15,
    /// Button remapping table.
    MouseKey = 0x16,
    /// Extended button function table.
    MouseFunction = 0x18,
    /// Sleep timer.
    SleepTime = 0x21,
    /// CRC-16 wrapper block.
    Crc = 0x24,
    /// Macro continuation segment (`0x2B`).
    MacroAppend = 0x2B,
    /// Firmware channel selector (`RAWM Gaming` / `Standard`).
    GamingChannel = 0x27,
    /// LED brightness.
    Brightness = 0x31,
    /// Reboot the device.
    Reboot = 0x33,
    /// Persist the RAM configuration to onboard flash.
    SaveConfigToFds = 0x34,
    /// Factory restore.
    Restore = 0x35,
    /// Read the receiver RSSI.
    ReadRssi = 0x42,
}

impl CfgId {
    /// Returns the wire representation of the configuration identifier.
    #[must_use]
    pub const fn as_u8(self) -> u8 {
        self as u8
    }

    /// Parses a configuration identifier.
    #[must_use]
    pub const fn from_u8(value: u8) -> Option<Self> {
        match value {
            0x03 => Some(Self::Reset),
            0x05 => Some(Self::Macro),
            0x12 => Some(Self::Light),
            0x15 => Some(Self::MouseParam),
            0x16 => Some(Self::MouseKey),
            0x18 => Some(Self::MouseFunction),
            0x21 => Some(Self::SleepTime),
            0x24 => Some(Self::Crc),
            0x2B => Some(Self::MacroAppend),
            0x27 => Some(Self::GamingChannel),
            0x31 => Some(Self::Brightness),
            0x33 => Some(Self::Reboot),
            0x34 => Some(Self::SaveConfigToFds),
            0x35 => Some(Self::Restore),
            0x42 => Some(Self::ReadRssi),
            _ => None,
        }
    }

    /// Returns `true` when the identifier is a fire-and-forget action.
    #[must_use]
    pub const fn is_action(self) -> bool {
        matches!(
            self,
            Self::Reboot | Self::SaveConfigToFds | Self::Restore | Self::ReadRssi
        )
    }
}

/// Operating-system identifier sent in the `QUERY` payload.
pub const OS_PC: u8 = 3;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn command_round_trip() {
        for cmd in [
            Cmd::Query,
            Cmd::QueryResult,
            Cmd::Config,
            Cmd::Action,
            Cmd::Notify,
            Cmd::Ping,
        ] {
            assert_eq!(Cmd::from_u8(cmd.as_u8()), cmd);
        }
        assert_eq!(Cmd::from_u8(0x7), Cmd::Other(0x7));
    }

    #[test]
    fn cfg_round_trip() {
        for cfg in [
            CfgId::Reset,
            CfgId::Macro,
            CfgId::MacroAppend,
            CfgId::Light,
            CfgId::MouseParam,
            CfgId::MouseKey,
            CfgId::MouseFunction,
            CfgId::SleepTime,
            CfgId::Crc,
            CfgId::GamingChannel,
            CfgId::Brightness,
            CfgId::Reboot,
            CfgId::SaveConfigToFds,
            CfgId::Restore,
            CfgId::ReadRssi,
        ] {
            assert_eq!(CfgId::from_u8(cfg.as_u8()), Some(cfg));
        }
        assert_eq!(CfgId::from_u8(0x00), None);
    }
}
