use thiserror::Error;

/// Errors produced by the profile layer.
#[derive(Debug, Error)]
pub enum Error {
    /// A filesystem operation failed.
    #[error("io error: {0}")]
    Io(#[from] std::io::Error),
    /// A JSON document could not be parsed or serialized.
    #[error("json error: {0}")]
    Json(#[from] serde_json::Error),
    /// The requested profile does not exist.
    #[error("profile not found: {0}")]
    ProfileNotFound(String),
    /// A profile identifier is not a safe file name.
    #[error("invalid profile id: {0}")]
    InvalidId(String),
    /// A rule references a profile that does not exist.
    #[error("rule {rule} references unknown profile {profile}")]
    UnknownProfile { rule: String, profile: String },
}

/// Convenience alias used across the profile crate.
pub type Result<T> = std::result::Result<T, Error>;
