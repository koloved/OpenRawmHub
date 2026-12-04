use thiserror::Error;

/// Errors produced by the application crate.
#[derive(Debug, Error)]
pub enum Error {
    /// A filesystem or socket operation failed.
    #[error("io error: {0}")]
    Io(#[from] std::io::Error),
    /// A JSON document could not be parsed or serialized.
    #[error("json error: {0}")]
    Json(#[from] serde_json::Error),
    /// The IPC channel failed.
    #[error("ipc error: {0}")]
    Ipc(String),
    /// The HID layer failed.
    #[error("hid error: {0}")]
    Hid(#[from] rawm_hid::Error),
    /// The profile layer failed.
    #[error("profile error: {0}")]
    Profile(#[from] rawm_profiles::Error),
    /// The platform layer failed.
    #[error("platform error: {0}")]
    Platform(#[from] rawm_platform::Error),
    /// The protocol layer failed.
    #[error("protocol error: {0}")]
    Protocol(#[from] rawm_protocol::Error),
    /// The UI could not start.
    #[error("ui error: {0}")]
    Ui(String),
    /// No daemon is listening on the IPC endpoint.
    #[error("the OpenRawmHub daemon is not running")]
    DaemonNotRunning,
}

/// Convenience alias used across the application crate.
pub type Result<T> = std::result::Result<T, Error>;
