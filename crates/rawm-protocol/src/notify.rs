//! `NOTIFY (0x0B)` event parsing.

use serde::{Deserialize, Serialize};

use crate::{Error, Result};

/// Active CPI changed.
pub const NOTIFY_CPI: u8 = 0x00;
/// Polling rate changed.
pub const NOTIFY_POLLING: u8 = 0x01;
/// JSON device information chunk.
pub const NOTIFY_INFO: u8 = 0x0C;
/// Battery telemetry.
pub const NOTIFY_BATTERY: u8 = 0x17;
/// Receiver RSSI.
pub const NOTIFY_RSSI: u8 = 0x1C;
/// Mouse button/function configuration read-back entry or stream marker.
pub const NOTIFY_MOUSE_CONFIG: u8 = 0x14;
/// Glass Mode changed.
pub const NOTIFY_GLASS_MODE: u8 = 0x21;
/// Active onboard slot changed.
pub const NOTIFY_ONBOARD_INDEX: u8 = 0x22;
/// Per-slot onboard status bitmasks changed.
pub const NOTIFY_ONBOARD_STATUS: u8 = 0x23;

/// A decoded `NOTIFY` event.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum NotifyEvent {
    /// The active CPI changed.
    Cpi(u32),
    /// The polling rate changed.
    Polling(u16),
    /// A JSON information chunk.
    Info(String),
    /// Battery telemetry; `percent` is already a percentage.
    Battery {
        /// Charge level in percent.
        percent: u8,
        /// Whether the device reports charging.
        charging: bool,
    },
    /// Receiver signal strength in dBm.
    Rssi(u8),
    /// Start of a `NOTIFY 0x14` key configuration read-back stream for `slot`.
    MouseConfigStart {
        /// Zero-based onboard slot index.
        slot: u8,
    },
    /// One sub-frame inside a `NOTIFY 0x14` key configuration read-back stream.
    MouseConfigEntry {
        /// Encoded inner `CMD_CONFIG` frame bytes (`0x16`, `0x18`, etc.).
        raw_frame: Vec<u8>,
    },
    /// End of a `NOTIFY 0x14` key configuration read-back stream (`0xFF`).
    MouseConfigEnd,
    /// The active onboard slot changed.
    OnboardIndex(u8),
    /// Updated per-slot onboard status bitmasks.
    OnboardStatus(Vec<u8>),
    /// An event this build does not decode.
    Other {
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
            Self::Cpi(_) => NOTIFY_CPI,
            Self::Polling(_) => NOTIFY_POLLING,
            Self::Info(_) => NOTIFY_INFO,
            Self::Battery { .. } => NOTIFY_BATTERY,
            Self::Rssi(_) => NOTIFY_RSSI,
            Self::MouseConfigStart { .. }
            | Self::MouseConfigEntry { .. }
            | Self::MouseConfigEnd => NOTIFY_MOUSE_CONFIG,
            Self::OnboardIndex(_) => NOTIFY_ONBOARD_INDEX,
            Self::OnboardStatus(_) => NOTIFY_ONBOARD_STATUS,
            Self::Other { kind, .. } => *kind,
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
    let (&kind, value) = payload.split_first().ok_or(Error::PayloadTooShort {
        expected: 1,
        actual: 0,
    })?;
    let need = |count: usize| -> Result<()> {
        if value.len() < count {
            return Err(Error::PayloadTooShort {
                expected: count + 1,
                actual: payload.len(),
            });
        }
        Ok(())
    };
    match kind {
        NOTIFY_CPI => {
            need(2)?;
            if value.len() >= 4 {
                Ok(NotifyEvent::Cpi(u32::from_le_bytes([
                    value[0], value[1], value[2], value[3],
                ])))
            } else {
                Ok(NotifyEvent::Cpi(u32::from(u16::from_le_bytes([
                    value[0], value[1],
                ]))))
            }
        }
        NOTIFY_POLLING => {
            need(2)?;
            Ok(NotifyEvent::Polling(u16::from_le_bytes([
                value[0], value[1],
            ])))
        }
        NOTIFY_INFO => {
            let text = std::str::from_utf8(value).map_err(|_| Error::InvalidUtf8)?;
            Ok(NotifyEvent::Info(text.to_owned()))
        }
        NOTIFY_BATTERY => {
            need(1)?;
            Ok(NotifyEvent::Battery {
                percent: value[0],
                charging: value.get(1).is_some_and(|flag| *flag != 0),
            })
        }
        NOTIFY_RSSI => {
            need(1)?;
            Ok(NotifyEvent::Rssi(value[0]))
        }
        NOTIFY_MOUSE_CONFIG => {
            need(1)?;
            if value.len() == 1 {
                if value[0] == 0xFF {
                    Ok(NotifyEvent::MouseConfigEnd)
                } else {
                    Ok(NotifyEvent::MouseConfigStart { slot: value[0] })
                }
            } else {
                Ok(NotifyEvent::MouseConfigEntry {
                    raw_frame: value.to_vec(),
                })
            }
        }
        NOTIFY_ONBOARD_INDEX => {
            need(1)?;
            Ok(NotifyEvent::OnboardIndex(value[0]))
        }
        NOTIFY_ONBOARD_STATUS => Ok(NotifyEvent::OnboardStatus(value.to_vec())),
        other => Ok(NotifyEvent::Other {
            kind: other,
            data: value.to_vec(),
        }),
    }
}

/// Converts a single-cell LiPo voltage into a percentage using the vendor
/// battery table.
///
/// The table is ordered from full to empty; the returned value is the index of
/// the first threshold the voltage still reaches, scaled to `0..=100`.
#[must_use]
pub fn battery_percent(millivolts: u16, levels: &[u16]) -> u8 {
    if levels.is_empty() {
        return 0;
    }
    let count = levels.len();
    for (index, threshold) in levels.iter().enumerate() {
        if millivolts >= *threshold {
            let remaining = count - index;
            return u8::try_from(remaining * 100 / count).unwrap_or(100);
        }
    }
    0
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn cpi_event() {
        assert_eq!(
            parse(&[NOTIFY_CPI, 0x20, 0x03]).expect("parses"),
            NotifyEvent::Cpi(800)
        );
        assert_eq!(
            parse(&[NOTIFY_CPI, 0x40, 0x1F, 0x00, 0x00]).expect("parses"),
            NotifyEvent::Cpi(8000)
        );
    }

    #[test]
    fn battery_event_is_a_percentage() {
        assert_eq!(
            parse(&[NOTIFY_BATTERY, 85, 1]).expect("parses"),
            NotifyEvent::Battery {
                percent: 85,
                charging: true
            }
        );
    }

    #[test]
    fn polling_and_rssi_events() {
        assert_eq!(
            parse(&[NOTIFY_POLLING, 0xE8, 0x03]).expect("parses"),
            NotifyEvent::Polling(1000)
        );
        assert_eq!(
            parse(&[NOTIFY_RSSI, 0xD8]).expect("parses"),
            NotifyEvent::Rssi(0xD8)
        );
    }

    #[test]
    fn info_chunk_is_text() {
        let mut payload = vec![NOTIFY_INFO];
        payload.extend_from_slice(br#"{"r":"1.7.2"}"#);
        assert_eq!(
            parse(&payload).expect("parses"),
            NotifyEvent::Info(r#"{"r":"1.7.2"}"#.to_owned())
        );
    }

    #[test]
    fn mouse_config_and_onboard_events() {
        assert_eq!(
            parse(&[NOTIFY_MOUSE_CONFIG, 0x00]).expect("start"),
            NotifyEvent::MouseConfigStart { slot: 0 }
        );
        assert_eq!(
            parse(&[NOTIFY_MOUSE_CONFIG, 0xFF]).expect("end"),
            NotifyEvent::MouseConfigEnd
        );
        let raw_entry = vec![0x03, 0x0A, 0x16, 0x01, 0x0F, 0x00, 0x01, 0x03, 0x00, 0x00];
        let mut payload = vec![NOTIFY_MOUSE_CONFIG];
        payload.extend_from_slice(&raw_entry);
        assert_eq!(
            parse(&payload).expect("entry"),
            NotifyEvent::MouseConfigEntry {
                raw_frame: raw_entry
            }
        );
        assert_eq!(
            parse(&[NOTIFY_ONBOARD_INDEX, 0x02]).expect("slot"),
            NotifyEvent::OnboardIndex(2)
        );
        assert_eq!(
            parse(&[NOTIFY_ONBOARD_STATUS, 0x81, 0x82]).expect("status"),
            NotifyEvent::OnboardStatus(vec![0x81, 0x82])
        );
    }

    #[test]
    fn unknown_kind_is_preserved() {
        let event = parse(&[0x7E, 0x01]).expect("parses");
        assert_eq!(
            event,
            NotifyEvent::Other {
                kind: 0x7E,
                data: vec![0x01]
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
    fn battery_table_is_monotonic() {
        let levels = [
            4100u16, 4020, 3900, 3790, 3720, 3670, 3630, 3610, 3560, 3480, 3200,
        ];
        let mut previous = 0;
        for millivolts in (3100..=4200).step_by(10) {
            let percent = battery_percent(millivolts, &levels);
            assert!(percent >= previous, "{millivolts} mV regressed");
            assert!(percent <= 100);
            previous = percent;
        }
        assert_eq!(battery_percent(4200, &levels), 100);
        assert_eq!(battery_percent(3100, &levels), 0);
    }
}
