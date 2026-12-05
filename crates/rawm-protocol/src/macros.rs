//! `CFG.MACRO (0x05)` / `CFG.MACRO_APPEND (0x2B)` macro encoding and decoding.
//!
//! Confirmed against `send_event_config_macro` and `add_key_info` in the
//! vendor web bundle (`RAWM HUBv3.0 beta`).

use serde::{Deserialize, Serialize};

use crate::buttons::{MediaKey, MouseButton, MouseKeyType, hid_usage_label};
use crate::cmd::CfgId;
use crate::frame::Frame;
use crate::{Error, Result};

/// Maximum number of hardware actions carried by one `0x05`/`0x2B` segment.
pub const MACRO_SEG_SIZE: usize = 56;
/// Hardware maximum number of actions in a macro.
pub const MACRO_MAX_ACTIONS: usize = 200;

const TOUCH_EVENT_DOWN: u8 = 0x00;
const TOUCH_EVENT_UP: u8 = 0x02;

/// Macro playback trigger mode on the device.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum MacroTrigger {
    /// Run once on button press (`MACRO_TYPE_PRESS = 0`).
    #[default]
    OnPress,
    /// Run once on button release (`MACRO_TYPE_RELEASE = 1`).
    OnRelease,
    /// Repeat while held (`MACRO_TYPE_REPEAT = 2`).
    Hold,
    /// Toggle repeating playback (`MACRO_TYPE_TOGGLE_REPEAT = 6`).
    Toggle,
}

impl MacroTrigger {
    /// All selectable UI trigger modes.
    pub const ALL: [Self; 4] = [Self::Hold, Self::Toggle, Self::OnPress, Self::OnRelease];

    /// Human-readable trigger label.
    #[must_use]
    pub const fn label(self) -> &'static str {
        match self {
            Self::OnPress => "On press",
            Self::OnRelease => "On release",
            Self::Hold => "Hold",
            Self::Toggle => "Toggle",
        }
    }

    /// Wire `macro_type` byte.
    #[must_use]
    pub const fn to_wire(self) -> u8 {
        match self {
            Self::OnPress => 0x00,
            Self::OnRelease => 0x01,
            Self::Hold => 0x02,
            Self::Toggle => 0x06,
        }
    }

    /// Parses wire `macro_type` byte.
    #[must_use]
    pub const fn from_wire(value: u8) -> Self {
        match value {
            0x01 => Self::OnRelease,
            0x02 | 0x04 => Self::Hold,
            0x06 => Self::Toggle,
            _ => Self::OnPress,
        }
    }
}

/// Target input emitted by a macro step.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(tag = "kind", content = "value", rename_all = "snake_case")]
pub enum MacroTarget {
    /// Mouse button press/release (`1..=8`).
    Mouse(MouseButton),
    /// USB HID keyboard usage (`0x04..=0xE7`).
    Key(u8),
    /// Consumer media key (`1..=16`).
    Media(MediaKey),
}

impl Default for MacroTarget {
    fn default() -> Self {
        Self::Mouse(MouseButton::Left)
    }
}

impl MacroTarget {
    /// Short display label.
    #[must_use]
    pub fn label(self) -> String {
        match self {
            Self::Mouse(MouseButton::Left) => "Mouse 1".to_owned(),
            Self::Mouse(MouseButton::Right) => "Mouse 2".to_owned(),
            Self::Mouse(MouseButton::Middle) => "Mouse 3".to_owned(),
            Self::Mouse(MouseButton::Back) => "Mouse 4".to_owned(),
            Self::Mouse(MouseButton::Forward) => "Mouse 5".to_owned(),
            Self::Mouse(MouseButton::Button6) => "Mouse 6".to_owned(),
            Self::Mouse(MouseButton::Button7) => "Mouse 7".to_owned(),
            Self::Mouse(MouseButton::Button8) => "Mouse 8".to_owned(),
            Self::Key(usage) => hid_usage_label(usage),
            Self::Media(key) => format!("{key:?}"),
        }
    }
}

/// One editable action inside a macro sequence.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(tag = "step", rename_all = "snake_case")]
pub enum MacroStep {
    /// Key or mouse button press (`TOUCH_EVENT_DOWN = 0x00`).
    Down {
        /// Target key or mouse button.
        target: MacroTarget,
        /// Duration held before next step (`0` when separated by explicit `Delay`).
        #[serde(default)]
        delay_ms: u16,
    },
    /// Key or mouse button release (`TOUCH_EVENT_UP = 0x02`).
    Up {
        /// Target key or mouse button.
        target: MacroTarget,
        /// Duration after release before next step.
        #[serde(default)]
        delay_ms: u16,
    },
    /// Explicit wait duration in milliseconds.
    Delay {
        /// Milliseconds to wait.
        ms: u16,
    },
}

impl MacroStep {
    /// Delay milliseconds contributed by this step.
    #[must_use]
    pub const fn delay_ms(self) -> u16 {
        match self {
            Self::Down { delay_ms, .. } | Self::Up { delay_ms, .. } => delay_ms,
            Self::Delay { ms } => ms,
        }
    }
}

/// A named user macro stored in application configuration and uploadable via `0x05`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct MacroDef {
    /// Unique numeric identifier referenced by `Action::Macro`.
    pub id: u32,
    /// User-visible name.
    pub name: String,
    /// Playback mode (`Hold`, `Toggle`, `OnPress`, `OnRelease`).
    #[serde(default)]
    pub trigger: MacroTrigger,
    /// Ordered list of press, release, and delay steps.
    #[serde(default)]
    pub steps: Vec<MacroStep>,
}

impl MacroDef {
    /// Total duration of all delays in milliseconds.
    #[must_use]
    pub fn total_duration_ms(&self) -> u32 {
        self.steps.iter().map(|s| u32::from(s.delay_ms())).sum()
    }

    /// Number of discrete hardware key/mouse events (excluding pure `Delay` merges).
    #[must_use]
    pub fn action_count(&self) -> usize {
        self.steps
            .iter()
            .filter(|s| !matches!(s, MacroStep::Delay { .. }))
            .count()
    }

    /// Encodes this macro bound to `trigger_ids` into `CFG.MACRO (0x05)` and
    /// optional `CFG.MACRO_APPEND (0x2B)` frames (`send_event_config_macro`).
    #[must_use]
    pub fn to_config_frames(&self, trigger_ids: &[u8]) -> Vec<Frame> {
        if trigger_ids.is_empty() || trigger_ids.len() > 2 {
            return Vec::new();
        }
        let compiled = compile_hw_actions(&self.steps);
        if compiled.is_empty() {
            return Vec::new();
        }
        let mut frames = Vec::new();
        let total_chunks = compiled.len().div_ceil(MACRO_SEG_SIZE);
        for (chunk_idx, chunk) in compiled.chunks(MACRO_SEG_SIZE).enumerate() {
            let cfg = if chunk_idx == 0 {
                CfgId::Macro
            } else {
                CfgId::MacroAppend
            };
            let mut data = Vec::with_capacity(8 + chunk.len() * 14);
            data.push(trigger_ids.len() as u8);
            data.extend_from_slice(trigger_ids);
            data.push(self.trigger.to_wire());
            // end_key = first trigger ID when Toggle mode, else 0.
            let end_key = if self.trigger == MacroTrigger::Toggle {
                trigger_ids[0]
            } else {
                0
            };
            data.push(end_key);
            data.push(chunk.len() as u8);
            for act in chunk {
                data.extend_from_slice(&0u16.to_le_bytes()); // x
                data.extend_from_slice(&0u16.to_le_bytes()); // y
                data.extend_from_slice(&act.interval_ms.to_le_bytes());
                data.extend_from_slice(&0u16.to_le_bytes()); // continue_time
                data.push(CfgId::MouseKey.as_u8()); // style = CONFIG_TYPE_MOUSE_KEY (0x16)
                data.push(act.kind as u8);
                data.push(act.code);
                data.push(if act.is_down {
                    TOUCH_EVENT_DOWN
                } else {
                    TOUCH_EVENT_UP
                });
                data.extend_from_slice(&act.keep_ms.to_le_bytes());
            }
            data.push(0x00);
            data.push(0x00); // flags
            data.push(0x00); // toggle_key
            let mut seq = u8::try_from(chunk_idx).unwrap_or(0) & 0x7F;
            if chunk_idx + 1 < total_chunks {
                seq |= 0x80;
            }
            data.push(seq);
            frames.push(Frame::config(cfg, &data));
        }
        frames
    }
}

#[derive(Debug, Clone, Copy)]
struct HwMacroAction {
    interval_ms: u16,
    kind: MouseKeyType,
    code: u8,
    is_down: bool,
    keep_ms: u16,
}

fn compile_hw_actions(steps: &[MacroStep]) -> Vec<HwMacroAction> {
    let mut out: Vec<HwMacroAction> = Vec::new();
    let mut pending_interval: u16 = 0;

    for step in steps.iter().copied() {
        if out.len() >= MACRO_MAX_ACTIONS {
            break;
        }
        match step {
            MacroStep::Delay { ms } => {
                if let Some(last) = out.last_mut() {
                    last.keep_ms = last.keep_ms.saturating_add(ms);
                } else {
                    pending_interval = pending_interval.saturating_add(ms);
                }
            }
            MacroStep::Down { target, delay_ms } | MacroStep::Up { target, delay_ms } => {
                let (kind, code) = match target {
                    MacroTarget::Mouse(btn) => (MouseKeyType::Mkey, btn.wire_code()),
                    MacroTarget::Key(usage) => (MouseKeyType::Kbd, usage),
                    MacroTarget::Media(media) => (MouseKeyType::Media, media.wire_code()),
                };
                let is_down = matches!(step, MacroStep::Down { .. });
                out.push(HwMacroAction {
                    interval_ms: pending_interval,
                    kind,
                    code,
                    is_down,
                    keep_ms: delay_ms,
                });
                pending_interval = 0;
            }
        }
    }
    out
}

/// Decodes one `CFG.MACRO (0x05)` or `CFG.MACRO_APPEND (0x2B)` payload into `(trigger_ids, MacroTrigger, steps)`.
///
/// # Errors
///
/// Returns [`Error::PayloadTooShort`] if truncated.
pub fn decode_macro_payload(data: &[u8]) -> Result<(Vec<u8>, MacroTrigger, Vec<MacroStep>)> {
    if data.is_empty() {
        return Err(Error::PayloadTooShort {
            expected: 1,
            actual: 0,
        });
    }
    let key_len = usize::from(data[0]);
    if data.len() < 1 + key_len + 3 {
        return Err(Error::PayloadTooShort {
            expected: 4 + key_len,
            actual: data.len(),
        });
    }
    let triggers = data[1..1 + key_len].to_vec();
    let mut cursor = 1 + key_len;
    let macro_type = data[cursor];
    let _end_key = data[cursor + 1];
    let count = usize::from(data[cursor + 2]);
    cursor += 3;

    let mut steps = Vec::with_capacity(count * 2);
    for _ in 0..count {
        if cursor + 9 > data.len() {
            return Err(Error::PayloadTooShort {
                expected: cursor + 9,
                actual: data.len(),
            });
        }
        let interval = u16::from_le_bytes([data[cursor + 4], data[cursor + 5]]);
        let style = data[cursor + 8] & 0x7F;
        cursor += 9;
        if interval > 0 && steps.is_empty() {
            steps.push(MacroStep::Delay { ms: interval });
        }
        if style == CfgId::MouseKey.as_u8() {
            if cursor >= data.len() {
                break;
            }
            let kind_raw = data[cursor];
            cursor += 1;
            let has_loop = (kind_raw & 0x80) != 0;
            if has_loop {
                cursor += 2;
            }
            let kind = MouseKeyType::from_u8(kind_raw & 0x7F);
            match kind {
                Some(MouseKeyType::Kbd | MouseKeyType::Mkey | MouseKeyType::Media) => {
                    if cursor + 4 > data.len() {
                        break;
                    }
                    let code = data[cursor];
                    let ev = data[cursor + 1];
                    let keep = u16::from_le_bytes([data[cursor + 2], data[cursor + 3]]);
                    cursor += 4;
                    let target = match kind {
                        Some(MouseKeyType::Mkey) => {
                            MouseButton::from_wire_code(code).map(MacroTarget::Mouse)
                        }
                        Some(MouseKeyType::Media) => {
                            MediaKey::from_wire_code(code).map(MacroTarget::Media)
                        }
                        _ => Some(MacroTarget::Key(code)),
                    };
                    if let Some(target) = target {
                        let s = if ev == TOUCH_EVENT_DOWN {
                            MacroStep::Down {
                                target,
                                delay_ms: 0,
                            }
                        } else {
                            MacroStep::Up {
                                target,
                                delay_ms: 0,
                            }
                        };
                        steps.push(s);
                        if keep > 0 {
                            steps.push(MacroStep::Delay { ms: keep });
                        }
                    }
                }
                Some(MouseKeyType::Move) => {
                    cursor += 5;
                }
                Some(MouseKeyType::Position) => {
                    cursor += 6;
                }
                Some(MouseKeyType::Wheel | MouseKeyType::AcPan) => {
                    cursor += 3;
                }
                None => break,
            }
        }
    }

    Ok((triggers, MacroTrigger::from_wire(macro_type), steps))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rapid_fire_macro_round_trips_wire_format() {
        let def = MacroDef {
            id: 1,
            name: "Rapid fire".to_owned(),
            trigger: MacroTrigger::Hold,
            steps: vec![
                MacroStep::Down {
                    target: MacroTarget::Mouse(MouseButton::Left),
                    delay_ms: 0,
                },
                MacroStep::Delay { ms: 40 },
                MacroStep::Up {
                    target: MacroTarget::Mouse(MouseButton::Left),
                    delay_ms: 0,
                },
            ],
        };
        assert_eq!(def.total_duration_ms(), 40);
        let frames = def.to_config_frames(&[0x0F]);
        assert_eq!(frames.len(), 1);
        assert_eq!(frames[0].cfg_id(), Some(CfgId::Macro));

        let (triggers, trigger, decoded_steps) =
            decode_macro_payload(&frames[0].payload[1..]).expect("decodes");
        assert_eq!(triggers, vec![0x0F]);
        assert_eq!(trigger, MacroTrigger::Hold);
        assert_eq!(decoded_steps, def.steps);
    }
}
