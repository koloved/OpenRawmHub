//! RGB colour used by lighting and per-stage DPI indicators.

use serde::{Deserialize, Serialize};

/// An 8-bit-per-channel RGB colour.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct Rgb {
    /// Red channel.
    pub r: u8,
    /// Green channel.
    pub g: u8,
    /// Blue channel.
    pub b: u8,
}

impl Rgb {
    /// Black, the default colour of an unconfigured stage.
    pub const BLACK: Self = Self::new(0, 0, 0);

    /// Creates a colour from its channels.
    #[must_use]
    pub const fn new(r: u8, g: u8, b: u8) -> Self {
        Self { r, g, b }
    }

    /// Parses a `#RRGGBB` string.
    ///
    /// # Errors
    ///
    /// Returns [`crate::Error::InvalidValue`] when the string is not a
    /// six-digit hexadecimal colour.
    pub fn from_hex(value: &str) -> crate::Result<Self> {
        let digits = value.strip_prefix('#').unwrap_or(value);
        if digits.len() != 6 {
            return Err(crate::Error::InvalidValue {
                field: "rgb_hex",
                value: i64::try_from(digits.len()).unwrap_or(-1),
            });
        }
        let parse = |range: std::ops::Range<usize>| -> crate::Result<u8> {
            u8::from_str_radix(&digits[range], 16).map_err(|_| crate::Error::InvalidValue {
                field: "rgb_hex",
                value: -1,
            })
        };
        Ok(Self::new(parse(0..2)?, parse(2..4)?, parse(4..6)?))
    }

    /// Formats the colour as `#RRGGBB`.
    #[must_use]
    pub fn to_hex(self) -> String {
        format!("#{:02X}{:02X}{:02X}", self.r, self.g, self.b)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn hex_round_trip() {
        let colour = Rgb::from_hex("#1E90FF").expect("valid");
        assert_eq!(colour, Rgb::new(0x1E, 0x90, 0xFF));
        assert_eq!(colour.to_hex(), "#1E90FF");
    }

    #[test]
    fn hex_without_hash_is_accepted() {
        assert_eq!(Rgb::from_hex("00FF00").expect("valid"), Rgb::new(0, 255, 0));
    }

    #[test]
    fn malformed_hex_is_rejected() {
        assert!(Rgb::from_hex("#12345").is_err());
        assert!(Rgb::from_hex("#GGGGGG").is_err());
    }
}
