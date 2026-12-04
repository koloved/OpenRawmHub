//! The JSON-lines protocol spoken between the UI and the daemon.

use rawm_profiles::{AppConfig, Profile};
use rawm_protocol::device::{DeviceKind, Transport};
use serde::{Deserialize, Serialize};

/// A request sent by the UI (or the launcher) to the daemon.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "request", rename_all = "snake_case")]
pub enum Request {
    /// Liveness probe.
    Ping,
    /// Open or focus the settings window.
    OpenUi,
    /// Read the current daemon state.
    GetState,
    /// List every stored profile.
    ListProfiles,
    /// Apply a stored profile to its device.
    ApplyProfile {
        /// Profile identifier.
        id: String,
    },
    /// Create or update a profile.
    SaveProfile {
        /// The profile to persist.
        profile: Box<Profile>,
    },
    /// Delete a profile.
    DeleteProfile {
        /// Profile identifier.
        id: String,
    },
    /// Replace the application configuration.
    SetConfig {
        /// The new configuration.
        config: Box<AppConfig>,
    },
    /// Set the active DPI of a device.
    SetDpi {
        /// Device identifier.
        device: String,
        /// X DPI.
        dpi_x: u16,
        /// Y DPI.
        dpi_y: u16,
    },
    /// Set the polling rate of a device.
    SetPollingRate {
        /// Device identifier.
        device: String,
        /// Polling rate in Hz.
        rate: u16,
    },
    /// Persist the current RAM configuration to onboard flash.
    SaveToOnboard {
        /// Device identifier.
        device: String,
    },
    /// Factory-restore a device.
    Restore {
        /// Device identifier.
        device: String,
    },
    /// Reboot a device.
    Reboot {
        /// Device identifier.
        device: String,
    },
    /// Stop the daemon.
    Shutdown,
}

/// A reply from the daemon.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "response", rename_all = "snake_case")]
pub enum Response {
    /// The request succeeded without a payload.
    Ok,
    /// The request failed.
    Error {
        /// Human-readable reason.
        message: String,
    },
    /// The current daemon state.
    State(Box<DaemonState>),
    /// The stored profiles.
    Profiles(Vec<Profile>),
    /// The current configuration.
    Config(Box<AppConfig>),
}

/// A snapshot of one connected device.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct DeviceSnapshot {
    /// Stable device identifier.
    pub id: String,
    /// Model identifier.
    pub model_id: String,
    /// Human-readable model name.
    pub model_name: String,
    /// Mouse or keyboard.
    pub kind: DeviceKind,
    /// Attachment transport.
    pub transport: Transport,
    /// Firmware version, when known.
    pub firmware: Option<String>,
    /// Battery percentage, when known.
    pub battery_percent: Option<u8>,
    /// Whether the device reports charging.
    pub charging: bool,
    /// Receiver RSSI, when known.
    pub rssi: Option<i8>,
    /// Active X DPI.
    pub dpi_x: u16,
    /// Active Y DPI.
    pub dpi_y: u16,
    /// Polling rate in Hz.
    pub polling_rate: u16,
    /// Active onboard slot.
    pub onboard_index: u8,
    /// Whether the device is currently reachable.
    pub connected: bool,
}

/// The daemon state reported to the UI.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct DaemonState {
    /// Connected devices.
    pub devices: Vec<DeviceSnapshot>,
    /// Identifier of the rule currently in effect.
    pub active_rule: Option<String>,
    /// Identifier of the profile currently applied.
    pub active_profile: Option<String>,
    /// Whether auto-profiles are paused.
    pub paused: bool,
    /// Whether the daemon is running against virtual devices.
    pub mock: bool,
    /// Whether the daemon is running.
    pub running: bool,
}

impl Default for DaemonState {
    fn default() -> Self {
        Self {
            devices: Vec::new(),
            active_rule: None,
            active_profile: None,
            paused: false,
            mock: false,
            running: true,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn requests_round_trip() {
        let requests = [
            Request::Ping,
            Request::OpenUi,
            Request::GetState,
            Request::ListProfiles,
            Request::ApplyProfile {
                id: "gaming".to_owned(),
            },
            Request::SetDpi {
                device: "dev".to_owned(),
                dpi_x: 800,
                dpi_y: 800,
            },
            Request::Shutdown,
        ];
        for request in requests {
            let json = serde_json::to_string(&request).expect("serialize");
            let decoded: Request = serde_json::from_str(&json).expect("deserialize");
            assert_eq!(decoded, request);
        }
    }

    #[test]
    fn responses_round_trip() {
        let response = Response::State(Box::default());
        let json = serde_json::to_string(&response).expect("serialize");
        let decoded: Response = serde_json::from_str(&json).expect("deserialize");
        assert_eq!(decoded, response);
    }

    #[test]
    fn error_response_carries_a_message() {
        let response = Response::Error {
            message: "boom".to_owned(),
        };
        let json = serde_json::to_string(&response).expect("serialize");
        assert!(json.contains("boom"));
    }
}
