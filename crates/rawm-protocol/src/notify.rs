//! `NOTIFY (0x0B)` event parsing.

use serde::{Deserialize, Serialize};

use crate::{Error, Result};

/// Active CPI changed.
pub const NOTIFY_CPI: u8 = 0x00;
/// Polling rate changed.
pub const NOTIFY_POLLING: u8 = 0x01;
/// JSON device information chunk.
pub const NOTIFY_JSON_INFO: u8 = 0x0C;
/// Battery telemetry.
pub const NOTIFY_BATTERY: u8 = 0x17;
/// Receiver RSSI.
pub const NOTIFY_RSSI: u8 = 0x1C;
/// Glass Mode changed.
pub const NOTIFY_GLASS_MODE: u8 = 0x21;
/// Active onboard slot changed.
pub const NOTIFY_ONBOARD_INDEX: u8 = 0x22;

/// A decoded `NOTIFY` event.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum NotifyEvent {
    /// The active CPI changed.
    Cpi {
        /// X CPI.
        x: u16,
        /// Y CPI.
        y: u16,
    },
    /// The polling rate changed.
    PollingRate(u16),
    /// A JSON information chunk.
    JsonInfo(String),
    /// Battery telemetry.
    Battery {
        /// Pack voltage in millivolts.
        millivolts: u16,
        /// Whether the device reports charging.
        charging: bool,
    },
    /// Receiver signal strength in dBm.
    Rssi(i8),
    /// Glass Mode changed.
    GlassMode(bool),
    /// The active onboard slot changed.
    OnboardIndex(u8),
    /// An event this build does not decode.
    Unknown {
        /// Raw event kind.
        kind: u8,
        /// Raw payload after the kind byte.
        data: Vec<u8>,
    },
}

impl NotifyEvent {
    /// Returns the raw event kind byte.
    #[must_use]
    pub const fn kind(&self) -> u8 {
        match self {
            Self::Cpi { .. } => NOTIFY_CPI,
            Self::PollingRate(_) => NOTIFY_POLLING,
            Self::JsonInfo(_) => NOTIFY_JSON_INFO,
            Self::Battery { .. } => NOTIFY_BATTERY,
            Self::Rssi(_) => NOTIFY_RSSI,
            Self::GlassMode(_) => NOTIFY_GLASS_MODE,
            Self::OnboardIndex(_) => NOTIFY_ONBOARD_INDEX,
            Self::Unknown { kind, .. } => *kind,
        }
    }
}

/// Parses a `NOTIFY` payload (the bytes after the command byte).
///
/// # Errors
///
/// Returns [`Error::PayloadTooShort`] when the payload is empty or truncated
/// and [`Error::InvalidUtf8`] for a malformed JSON chunk.
pub fn parse(payload: &[u8]) -> Result<NotifyEvent> {
    let (&kind, rest) = payload.split_first().ok_or(Error::PayloadTooShort {
        expected: 1,
        actual: 0,
    })?;
    let need = |count: usize| -> Result<()> {
        if rest.len() < count {
            return Err(Error::PayloadTooShort {
                expected: count + 1,
                actual: payload.len(),
            });
        }
        Ok(())
    };
    match kind {
        NOTIFY_CPI => {
            need(4)?;
            Ok(NotifyEvent::Cpi {
                x: u16::from_le_bytes([rest[0], rest[1]]),
                y: u16::from_le_bytes([rest[2], rest[3]]),
            })
        }
        NOTIFY_POLLING => {
            need(2)?;
            Ok(NotifyEvent::PollingRate(u16::from_le_bytes([
                rest[0], rest[1],
            ])))
        }
        NOTIFY_JSON_INFO => {
            let text = std::str::from_utf8(rest).map_err(|_| Error::InvalidUtf8)?;
            Ok(NotifyEvent::JsonInfo(text.to_owned()))
        }
        NOTIFY_BATTERY => {
            need(3)?;
            Ok(NotifyEvent::Battery {
                millivolts: u16::from_le_bytes([rest[0], rest[1]]),
                charging: rest[2] != 0,
            })
        }
        NOTIFY_RSSI => {
            need(1)?;
            Ok(NotifyEvent::Rssi(rest[0] as i8))
        }
        NOTIFY_GLASS_MODE => {
            need(1)?;
            Ok(NotifyEvent::GlassMode(rest[0] != 0))
        }
        NOTIFY_ONBOARD_INDEX => {
            need(1)?;
            Ok(NotifyEvent::OnboardIndex(rest[0]))
        }
        other => Ok(NotifyEvent::Unknown {
            kind: other,
            data: rest.to_vec(),
        }),
    }
}

/// Converts a single-cell LiPo voltage into a battery percentage.
///
/// The curve is a piecewise-linear approximation of a typical single-cell
/// LiPo discharge profile and is clamped to `0..=100`.
#[must_use]
pub fn battery_percent(millivolts: u16) -> u8 {
    const CURVE: &[(u16, u8)] = &[
        (3000, 0),
        (3400, 10),
        (3600, 30),
        (3700, 50),
        (3800, 70),
        (3950, 85),
        (4100, 95),
        (4200, 100),
    ];
    let first = CURVE[0];
    if millivolts <= first.0 {
        return first.1;
    }
    for window in CURVE.windows(2) {
        let (low_mv, low_pct) = window[0];
        let (high_mv, high_pct) = window[1];
        if millivolts <= high_mv {
            let span_mv = u32::from(high_mv - low_mv);
            let span_pct = u32::from(high_pct - low_pct);
            let offset_mv = u32::from(millivolts - low_mv);
            let delta = (offset_mv * span_pct + span_mv / 2) / span_mv;
            return u8::try_from(u32::from(low_pct) + delta).unwrap_or(100);
        }
    }
    100
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn cpi_event() {
        let event = parse(&[NOTIFY_CPI, 0x20, 0x03, 0x20, 0x03]).expect("parses");
        assert_eq!(event, NotifyEvent::Cpi { x: 800, y: 800 });
    }

    #[test]
    fn battery_event() {
        let event = parse(&[NOTIFY_BATTERY, 0x9C, 0x0F, 0x01]).expect("parses");
        assert_eq!(
            event,
            NotifyEvent::Battery {
                millivolts: 3996,
                charging: true
            }
        );
    }

    #[test]
    fn rssi_is_signed() {
        let event = parse(&[NOTIFY_RSSI, 0xD8]).expect("parses");
        assert_eq!(event, NotifyEvent::Rssi(-40));
    }

    #[test]
    fn json_info_event() {
        let mut payload = vec![NOTIFY_JSON_INFO];
        payload.extend_from_slice(br#"{"model":"SA-MH01"}"#);
        assert_eq!(
            parse(&payload).expect("parses"),
            NotifyEvent::JsonInfo(r#"{"model":"SA-MH01"}"#.to_owned())
        );
    }

    #[test]
    fn unknown_kind_is_preserved() {
        let event = parse(&[0x7E, 0x01, 0x02]).expect("parses");
        assert_eq!(
            event,
            NotifyEvent::Unknown {
                kind: 0x7E,
                data: vec![0x01, 0x02]
            }
        );
        assert_eq!(event.kind(), 0x7E);
    }

    #[test]
    fn truncated_payload_is_rejected() {
        assert!(matches!(parse(&[]), Err(Error::PayloadTooShort { .. })));
        assert!(matches!(
            parse(&[NOTIFY_CPI, 0x01]),
            Err(Error::PayloadTooShort { .. })
        ));
    }

    #[test]
    fn battery_curve_is_monotonic() {
        let mut previous = 0;
        for millivolts in (2900..=4300).step_by(10) {
            let percent = battery_percent(millivolts);
            assert!(percent >= previous, "{millivolts} mV regressed");
            assert!(percent <= 100);
            previous = percent;
        }
        assert_eq!(battery_percent(2900), 0);
        assert_eq!(battery_percent(4300), 100);
    }
}
