//! The JSON-lines protocol spoken between the UI and the daemon.

use rawm_profiles::{AppConfig, Lighting, Profile};
use rawm_protocol::buttons::MouseKeyMap;
use rawm_protocol::device::{DeviceKind, Transport};
use rawm_protocol::mouse::MouseParam;
use serde::{Deserialize, Serialize};

/// Category / direction of a captured diagnostic or HID packet entry.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum PacketDirection {
    /// Outbound host-to-device HID packet.
    Tx,
    /// Inbound device-to-host HID packet.
    Rx,
    /// IPC request/response trace (Developer mode).
    Ipc,
    /// Window focus or process watcher event (Developer mode).
    Watcher,
    /// Auto-profile switch decision or profile apply (Developer mode).
    Profile,
    /// Daemon/system/tray/log event (Developer mode).
    System,
}

/// One HID packet event displayed in the Debug tab.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PacketLogEntry {
    /// Milliseconds since the Unix epoch.
    pub unix_ms: u64,
    /// Packet direction.
    pub direction: PacketDirection,
    /// Model or device identifier.
    pub device: String,
    /// Short human-readable summary.
    pub summary: String,
    /// Hex-encoded report payload.
    pub hex: String,
}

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
    /// Read the persisted application configuration.
    GetConfig,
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
    /// Write the full mouse parameter block to device RAM.
    SetMouseParam {
        /// Device identifier.
        device: String,
        /// Updated mouse parameters.
        param: Box<MouseParam>,
    },
    /// Set the wireless sleep timeout in seconds.
    SetSleepTime {
        /// Device identifier.
        device: String,
        /// Sleep timer in seconds.
        seconds: u16,
    },
    /// Update mouse lighting mode and brightness.
    SetLighting {
        /// Device identifier.
        device: String,
        /// Lighting configuration.
        lighting: Lighting,
    },
    /// Update button remappings in device RAM.
    SetButtons {
        /// Device identifier.
        device: String,
        /// Button assignments.
        buttons: MouseKeyMap,
    },
    /// Read the recent HID packet log.
    GetDebugLog,
    /// Clear the daemon's HID packet log buffer.
    ClearDebugLog,
    /// Persist the current RAM configuration to onboard flash.
    SaveToOnboard {
        /// Device identifier.
        device: String,
        /// Optional zero-based target onboard slot (defaults to active slot).
        #[serde(default)]
        slot: Option<u8>,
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
    Profiles {
        /// Saved profiles sorted by name.
        profiles: Vec<Profile>,
    },
    /// The current configuration.
    Config(Box<AppConfig>),
    /// Recent HID packets and developer diagnostic entries.
    DebugLog {
        /// Captured packets and trace records.
        packets: Vec<PacketLogEntry>,
    },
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
    pub rssi: Option<u8>,
    /// Active X DPI.
    pub dpi_x: u16,
    /// Active Y DPI.
    pub dpi_y: u16,
    /// Polling rate in Hz.
    pub polling_rate: u16,
    /// Active onboard slot.
    pub onboard_index: u8,
    /// Total onboard slots reported by the device.
    #[serde(default = "default_onboard_slots")]
    pub onboard_slots: u8,
    /// Per-slot onboard status bitmasks (`0x80` cycle enable, `0x07` LED colour).
    #[serde(default)]
    pub onboard_status: Vec<u8>,
    /// Whether the device is currently reachable.
    pub connected: bool,
    /// Full mouse parameter block.
    #[serde(default)]
    pub param: MouseParam,
    /// Sleep timer in seconds.
    #[serde(default = "default_sleep")]
    pub sleep_time: u16,
    /// Lighting configuration.
    #[serde(default)]
    pub lighting: Lighting,
    /// Button remapping table.
    #[serde(default)]
    pub buttons: MouseKeyMap,
    /// True when a debounced onboard flash save is pending.
    #[serde(default)]
    pub syncing: bool,
}

const fn default_sleep() -> u16 {
    300
}

const fn default_onboard_slots() -> u8 {
    1
}

/// The daemon state reported to the UI.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct DaemonState {
    /// Connected devices.
    pub devices: Vec<DeviceSnapshot>,
    /// Identifier of the rule currently in effect.
    pub active_rule: Option<String>,
    /// Human-readable name of the active auto-profile rule.
    #[serde(default)]
    pub active_rule_name: Option<String>,
    /// Identifier of the profile currently applied.
    pub active_profile: Option<String>,
    /// Human-readable name of the active profile.
    #[serde(default)]
    pub active_profile_name: Option<String>,
    /// Whether auto-profiles are paused.
    pub paused: bool,
    /// Whether the daemon is running against virtual devices.
    pub mock: bool,
    /// Whether the daemon is running.
    pub running: bool,
    /// Set to `true` while the daemon is shutting down so open UI windows exit.
    #[serde(default)]
    pub shutting_down: bool,
    /// Last tray icon registration status/error, if unavailable.
    #[serde(default)]
    pub tray_error: Option<String>,
    /// Binary build identifier so newer launches replace stale background daemons.
    #[serde(default)]
    pub build_id: String,
}

impl Default for DaemonState {
    fn default() -> Self {
        Self {
            devices: Vec::new(),
            active_rule: None,
            active_rule_name: None,
            active_profile: None,
            active_profile_name: None,
            paused: false,
            mock: false,
            running: true,
            shutting_down: false,
            tray_error: None,
            build_id: String::new(),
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
            Request::GetConfig,
            Request::ListProfiles,
            Request::GetDebugLog,
            Request::ClearDebugLog,
            Request::ApplyProfile {
                id: "gaming".to_owned(),
            },
            Request::SetDpi {
                device: "dev".to_owned(),
                dpi_x: 800,
                dpi_y: 800,
            },
            Request::SetSleepTime {
                device: "dev".to_owned(),
                seconds: 300,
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
        let responses = [
            Response::Ok,
            Response::Error {
                message: "boom".to_owned(),
            },
            Response::State(Box::default()),
            Response::Config(Box::default()),
            Response::Profiles {
                profiles: vec![Profile::new("default", "Default", "sa-mh01-24g")],
            },
            Response::DebugLog {
                packets: vec![PacketLogEntry {
                    unix_ms: 1_700_000_000_000,
                    direction: PacketDirection::Tx,
                    device: "SA-MH01".to_owned(),
                    summary: "QUERY".to_owned(),
                    hex: "51 00".to_owned(),
                }],
            },
        ];
        for response in responses {
            let json = serde_json::to_string(&response).expect("serialize");
            let decoded: Response = serde_json::from_str(&json).expect("deserialize");
            assert_eq!(decoded, response);
        }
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
