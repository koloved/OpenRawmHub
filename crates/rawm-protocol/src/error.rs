use thiserror::Error;

/// Errors produced while encoding or decoding RAWM protocol data.
#[derive(Debug, Error)]
pub enum Error {
    /// The buffer ended before a complete frame could be read.
    #[error("frame is too short: {0} bytes available")]
    FrameTooShort(usize),
    /// The chunk length header did not carry the `0x80` marker bit.
    #[error("invalid chunk header 0x{0:02X}")]
    InvalidChunkHeader(u8),
    /// The encoded chunk would not fit into a single HID report.
    #[error("chunk length {len} exceeds the maximum of {max}")]
    ChunkTooLong { len: usize, max: usize },
    /// The command byte is not part of the known command set.
    #[error("unknown command 0x{0:02X}")]
    UnknownCommand(u8),
    /// A payload was shorter than the layout requires.
    #[error("payload too short: expected at least {expected} bytes, got {actual}")]
    PayloadTooShort { expected: usize, actual: usize },
    /// A field carried a value outside its documented range.
    #[error("invalid value for {field}: {value}")]
    InvalidValue { field: &'static str, value: i64 },
    /// A `NOTIFY` JSON chunk was not valid UTF-8.
    #[error("invalid UTF-8 in JSON info chunk")]
    InvalidUtf8,
    /// A `NOTIFY` JSON chunk was not valid JSON.
    #[error("json error: {0}")]
    Json(#[from] serde_json::Error),
}

/// Convenience alias used across the protocol crate.
pub type Result<T> = std::result::Result<T, Error>;
