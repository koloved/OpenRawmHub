//! CRC-16/CCITT-FALSE, used by the `CFG.CRC (0x24)` integrity wrapper.
//!
//! Parameters (confirmed against the vendor protocol notes):
//! polynomial `0x1021`, initial value `0xFFFF`, no input/output reflection and
//! no final XOR.

/// Polynomial of CRC-16/CCITT-FALSE.
pub const POLY: u16 = 0x1021;

/// Initial register value of CRC-16/CCITT-FALSE.
pub const INIT: u16 = 0xFFFF;

/// Number of bytes the `CFG.CRC` wrapper appends to a payload.
pub const CRC_LEN: usize = 2;

/// Computes the CRC-16/CCITT-FALSE checksum of `data`.
///
/// ```
/// # use rawm_protocol::crc::crc16_ccitt_false;
/// assert_eq!(crc16_ccitt_false(b"123456789"), 0x29B1);
/// ```
#[must_use]
pub fn crc16_ccitt_false(data: &[u8]) -> u16 {
    let mut crc = INIT;
    for &byte in data {
        crc ^= u16::from(byte) << 8;
        for _ in 0..8 {
            crc = if crc & 0x8000 != 0 {
                (crc << 1) ^ POLY
            } else {
                crc << 1
            };
        }
    }
    crc
}

/// Appends the big-endian CRC-16 of `payload` to a copy of it.
#[must_use]
pub fn wrap(payload: &[u8]) -> Vec<u8> {
    let mut out = Vec::with_capacity(payload.len() + CRC_LEN);
    out.extend_from_slice(payload);
    out.extend_from_slice(&crc16_ccitt_false(payload).to_be_bytes());
    out
}

/// Splits a CRC-wrapped payload into `(payload, crc)` and verifies the checksum.
///
/// # Errors
///
/// Returns [`crate::Error::PayloadTooShort`] when fewer than two bytes are
/// available and [`crate::Error::InvalidValue`] when the checksum mismatches.
pub fn unwrap_and_verify(wrapped: &[u8]) -> crate::Result<(&[u8], u16)> {
    if wrapped.len() < CRC_LEN {
        return Err(crate::Error::PayloadTooShort {
            expected: CRC_LEN,
            actual: wrapped.len(),
        });
    }
    let split = wrapped.len() - CRC_LEN;
    let (payload, tail) = wrapped.split_at(split);
    let expected = u16::from_be_bytes([tail[0], tail[1]]);
    let actual = crc16_ccitt_false(payload);
    if expected != actual {
        return Err(crate::Error::InvalidValue {
            field: "crc16",
            value: i64::from(expected),
        });
    }
    Ok((payload, expected))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn known_vector() {
        assert_eq!(crc16_ccitt_false(b"123456789"), 0x29B1);
    }

    #[test]
    fn empty_input_is_the_init_value() {
        assert_eq!(crc16_ccitt_false(&[]), INIT);
    }

    #[test]
    fn wrap_round_trips() {
        let payload = [0x15, 0x00, 0x01, 0x02, 0x03];
        let wrapped = wrap(&payload);
        assert_eq!(wrapped.len(), payload.len() + CRC_LEN);
        let (decoded, crc) = unwrap_and_verify(&wrapped).expect("valid crc");
        assert_eq!(decoded, payload);
        assert_eq!(crc, crc16_ccitt_false(&payload));
    }

    #[test]
    fn corrupted_payload_is_rejected() {
        let mut wrapped = wrap(&[0x01, 0x02, 0x03]);
        wrapped[0] ^= 0xFF;
        assert!(unwrap_and_verify(&wrapped).is_err());
    }
}
