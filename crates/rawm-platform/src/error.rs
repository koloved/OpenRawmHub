use thiserror::Error;

/// Errors produced by the platform layer.
#[derive(Debug, Error)]
pub enum Error {
    /// A filesystem operation failed.
    #[error("io error: {0}")]
    Io(#[from] std::io::Error),
    /// A Windows API call failed.
    #[error("windows error: {0}")]
    Windows(String),
    /// A Unix API call failed.
    #[error("unix error: {0}")]
    Unix(String),
    /// The requested integration is not available on this platform.
    #[error("unsupported on this platform: {0}")]
    Unsupported(&'static str),
    /// The tray icon could not be created.
    #[error("tray error: {0}")]
    Tray(String),
    /// The watcher could not be started.
    #[error("watcher error: {0}")]
    Watcher(String),
}

/// Convenience alias used across the platform crate.
pub type Result<T> = std::result::Result<T, Error>;
