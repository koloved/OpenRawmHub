use thiserror::Error;

/// Errors produced by the HID layer.
#[derive(Debug, Error)]
pub enum Error {
    /// The underlying `hidapi` call failed.
    #[error("hid error: {0}")]
    Hid(String),
    /// The requested device is no longer present.
    #[error("device not found: {0}")]
    NotFound(String),
    /// The device is not a RAWM peripheral.
    #[error("device is not a RAWM peripheral")]
    NotRawm,
    /// A protocol frame could not be encoded or decoded.
    #[error("protocol error: {0}")]
    Protocol(#[from] rawm_protocol::Error),
    /// An OS call failed.
    #[error("io error: {0}")]
    Io(#[from] std::io::Error),
    /// The hot-plug listener could not be started.
    #[error("hot-plug listener error: {0}")]
    Hotplug(String),
}

/// Convenience alias used across the HID crate.
pub type Result<T> = std::result::Result<T, Error>;
