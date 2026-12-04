//! Command and configuration identifiers of the RAWM `CMD` envelope.

/// Top-level command byte carried by every framed message.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
#[repr(u8)]
pub enum Cmd {
    /// Host asks the device for a configuration block.
    Query = 0x01,
    /// Device answers a [`Cmd::Query`].
    QueryResult = 0x02,
    /// Host writes a configuration block.
    Config = 0x03,
    /// Host triggers a device action (save, restore, reboot, ...).
    Action = 0x06,
    /// Device pushes an unsolicited status update.
    Notify = 0x0B,
    /// Keep-alive / liveness probe.
    Ping = 0x0E,
}

impl Cmd {
    /// Returns the wire representation of the command.
    #[must_use]
    pub const fn as_u8(self) -> u8 {
        self as u8
    }

    /// Parses a command byte.
    #[must_use]
    pub const fn from_u8(value: u8) -> Option<Self> {
        match value {
            0x01 => Some(Self::Query),
            0x02 => Some(Self::QueryResult),
            0x03 => Some(Self::Config),
            0x06 => Some(Self::Action),
            0x0B => Some(Self::Notify),
            0x0E => Some(Self::Ping),
            _ => None,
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
            0x12 => Some(Self::Light),
            0x15 => Some(Self::MouseParam),
            0x16 => Some(Self::MouseKey),
            0x18 => Some(Self::MouseFunction),
            0x21 => Some(Self::SleepTime),
            0x24 => Some(Self::Crc),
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
            assert_eq!(Cmd::from_u8(cmd.as_u8()), Some(cmd));
        }
        assert_eq!(Cmd::from_u8(0x7F), None);
    }

    #[test]
    fn cfg_round_trip() {
        for cfg in [
            CfgId::Light,
            CfgId::MouseParam,
            CfgId::MouseKey,
            CfgId::MouseFunction,
            CfgId::SleepTime,
            CfgId::Crc,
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
