//! `CFG.MOUSE_KEY (0x16)` and `CFG.MOUSE_FUNCTION (0x18)` button remapping.
//!
//! All frame layouts, physical trigger IDs (`0x07`, `0x08`, `0x0A..=0x11`),
//! modifier scan codes (`0xE0..=0xE3`), `MOUSE_KEY_TYPE_*`, and `FUNCTION_*`
//! constants match `docs/protocol/buttons-and-functions.md`.

use serde::{Deserialize, Serialize};

use crate::cmd::{CfgId, Cmd};
use crate::frame::Frame;
use crate::{Error, Result};

/// Maximum number of primary buttons stored in a [`MouseKeyMap`].
pub const MAX_BUTTONS: usize = 8;

/// Trigger identifier for physical Wheel Up.
pub const TRIGGER_WHEEL_UP: u8 = 0x07;
/// Trigger identifier for physical Wheel Down.
pub const TRIGGER_WHEEL_DOWN: u8 = 0x08;
/// Base trigger identifier for physical mouse buttons (`M1 = 0x0A .. M8 = 0x11`).
pub const TRIGGER_BUTTON_BASE: u8 = 0x0A;

/// `MOUSE_KEY` action type selector (`type_code` byte in `0x16`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
#[repr(u8)]
pub enum MouseKeyType {
    /// USB HID Keyboard/Keypad usage ID (`0x00..=0xE7`).
    Kbd = 0x00,
    /// Mouse button (`1..=8`).
    Mkey = 0x01,
    /// Relative pointer movement (macros).
    Move = 0x02,
    /// Vertical scroll step (`0x40 + step` up, `0x40 - step` down).
    Wheel = 0x03,
    /// Consumer-control media code (`1..=16`).
    Media = 0x04,
    /// Horizontal tilt/pan step (`0x40 - step` left, `0x40 + step` right).
    AcPan = 0x05,
    /// Pointer position (macros).
    Position = 0x06,
}

impl MouseKeyType {
    /// Parses the wire `type_code` byte.
    #[must_use]
    pub const fn from_u8(value: u8) -> Option<Self> {
        match value {
            0x00 => Some(Self::Kbd),
            0x01 => Some(Self::Mkey),
            0x02 => Some(Self::Move),
            0x03 => Some(Self::Wheel),
            0x04 => Some(Self::Media),
            0x05 => Some(Self::AcPan),
            0x06 => Some(Self::Position),
            _ => None,
        }
    }
}

/// Touch trigger phases used by `CFG.MOUSE_FUNCTION (0x18)`.
pub const TOUCH_TYPE_PRESS: u8 = 0x02;
/// Release phase used by hold functions such as `FUNCTION_PRESS_CPI`.
pub const TOUCH_TYPE_RELEASE: u8 = 0x03;

/// Confirmed `FUNCTION_*` identifiers for `CFG.MOUSE_FUNCTION (0x18)`.
pub mod function_id {
    /// No function / disabled.
    pub const NONE: u8 = 0x00;
    /// Toggle/cycle CPI stage.
    pub const TOGGLE_CPI: u8 = 0x01;
    /// Next CPI stage.
    pub const NEXT_CPI: u8 = 0x02;
    /// Previous CPI stage.
    pub const PREVIOUS_CPI: u8 = 0x03;
    /// Hold-to-set temporary sniper CPI (`data = cpi / cpi_step`).
    pub const PRESS_CPI: u8 = 0x09;
    /// Increase CPI by one step.
    pub const NEXT_STEP_CPI: u8 = 0x0A;
    /// Decrease CPI by one step.
    pub const PREVIOUS_STEP_CPI: u8 = 0x0B;
    /// Flash battery indicator on the mouse.
    pub const SHOW_POWER: u8 = 0x0E;
    /// Toggle onboard profile cycling.
    pub const TOGGLE_ONBOARD: u8 = 0x11;
    /// Switch to next onboard profile slot.
    pub const NEXT_ONBOARD: u8 = 0x12;
    /// Switch to previous onboard profile slot.
    pub const PREVIOUS_ONBOARD: u8 = 0x13;
    /// Switch to explicit onboard slot `data`.
    pub const CHOOSE_ONBOARD: u8 = 0x14;
}

/// Wire modifier scan code for Left Control.
pub const MOD_LCTRL: u8 = 0xE0;
/// Wire modifier scan code for Left Shift.
pub const MOD_LSHIFT: u8 = 0xE1;
/// Wire modifier scan code for Left Alt.
pub const MOD_LALT: u8 = 0xE2;
/// Wire modifier scan code for Left Meta / Win / Command.
pub const MOD_LMETA: u8 = 0xE3;

/// Center bias used by `MOUSE_KEY_TYPE_WHEEL` and `MOUSE_KEY_TYPE_AC_PAN`.
const WHEEL_CENTER: u8 = 0x40;

/// Returns the wire trigger ID for a 0-based button index (`0 => M1 = 0x0A`).
#[must_use]
pub const fn button_trigger_id(index: usize) -> Option<u8> {
    if index < MAX_BUTTONS {
        Some(TRIGGER_BUTTON_BASE + index as u8)
    } else {
        None
    }
}

/// Converts a single wire trigger ID (`0x0A..=0x11`) into a 0-based button index.
#[must_use]
pub const fn trigger_id_to_button_index(trigger_id: u8) -> Option<usize> {
    if trigger_id >= TRIGGER_BUTTON_BASE && trigger_id < TRIGGER_BUTTON_BASE + (MAX_BUTTONS as u8) {
        Some((trigger_id - TRIGGER_BUTTON_BASE) as usize)
    } else {
        None
    }
}

/// A physical mouse button target (`MOUSE_KEY_TYPE_MKEY`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum MouseButton {
    /// Primary button (`code = 1`).
    Left,
    /// Secondary button (`code = 2`).
    Right,
    /// Wheel click (`code = 3`).
    Middle,
    /// Side button towards the user (`code = 4`).
    Back,
    /// Side button away from the user (`code = 5`).
    Forward,
    /// Extra mouse button 6 (`code = 6`).
    Button6,
    /// Extra mouse button 7 (`code = 7`).
    Button7,
    /// Extra mouse button 8 (`code = 8`).
    Button8,
}

impl MouseButton {
    /// Returns the wire code in `MOUSE_KEY_TYPE_MKEY` (`1..=8`).
    #[must_use]
    pub const fn wire_code(self) -> u8 {
        match self {
            Self::Left => 1,
            Self::Right => 2,
            Self::Middle => 3,
            Self::Back => 4,
            Self::Forward => 5,
            Self::Button6 => 6,
            Self::Button7 => 7,
            Self::Button8 => 8,
        }
    }

    /// Parses the wire code (`1..=8`).
    #[must_use]
    pub const fn from_wire_code(code: u8) -> Option<Self> {
        match code {
            1 => Some(Self::Left),
            2 => Some(Self::Right),
            3 => Some(Self::Middle),
            4 => Some(Self::Back),
            5 => Some(Self::Forward),
            6 => Some(Self::Button6),
            7 => Some(Self::Button7),
            8 => Some(Self::Button8),
            _ => None,
        }
    }
}

/// A scroll direction.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum ScrollDirection {
    /// Wheel up (`WHEEL` `0x41`).
    Up,
    /// Wheel down (`WHEEL` `0x3F`).
    Down,
    /// Tilt left (`AC_PAN` `0x3F`).
    Left,
    /// Tilt right (`AC_PAN` `0x41`).
    Right,
}

impl ScrollDirection {
    /// Returns the `(MouseKeyType, code)` wire pair with step = 1.
    #[must_use]
    pub const fn to_wire(self) -> (MouseKeyType, u8) {
        match self {
            Self::Up => (MouseKeyType::Wheel, WHEEL_CENTER + 1),
            Self::Down => (MouseKeyType::Wheel, WHEEL_CENTER - 1),
            Self::Left => (MouseKeyType::AcPan, WHEEL_CENTER - 1),
            Self::Right => (MouseKeyType::AcPan, WHEEL_CENTER + 1),
        }
    }

    /// Parses `(MouseKeyType, code)` into a [`ScrollDirection`].
    #[must_use]
    pub const fn from_wire(kind: MouseKeyType, code: u8) -> Option<Self> {
        match kind {
            MouseKeyType::Wheel => {
                if code > WHEEL_CENTER {
                    Some(Self::Up)
                } else if code < WHEEL_CENTER {
                    Some(Self::Down)
                } else {
                    None
                }
            }
            MouseKeyType::AcPan => {
                if code < WHEEL_CENTER {
                    Some(Self::Left)
                } else if code > WHEEL_CENTER {
                    Some(Self::Right)
                } else {
                    None
                }
            }
            _ => None,
        }
    }
}

/// A consumer-control media key (`MOUSE_KEY_TYPE_MEDIA`, `1..=16`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum MediaKey {
    /// Mute (`0x01`).
    Mute,
    /// Volume up (`0x02`).
    VolumeUp,
    /// Volume down (`0x03`).
    VolumeDown,
    /// Play / pause (`0x04`).
    PlayPause,
    /// Stop (`0x05`).
    Stop,
    /// Previous track (`0x06`).
    Previous,
    /// Next track (`0x07`).
    Next,
    /// Mail client (`0x08`).
    Email,
    /// Calculator (`0x09`).
    Calculator,
    /// File manager / My Computer (`0x0A`).
    MyComputer,
    /// Browser search (`0x0B`).
    WebSearch,
    /// Browser home (`0x0C`).
    Home,
    /// Browser refresh (`0x0D`).
    WebRefresh,
    /// Browser stop (`0x0E`).
    WebStop,
    /// Browser forward (`0x0F`).
    WebForward,
    /// Browser back (`0x10`).
    WebBack,
}

impl MediaKey {
    /// Every supported media key in confirmed wire-code order.
    pub const ALL: [Self; 16] = [
        Self::Mute,
        Self::VolumeUp,
        Self::VolumeDown,
        Self::PlayPause,
        Self::Stop,
        Self::Previous,
        Self::Next,
        Self::Email,
        Self::Calculator,
        Self::MyComputer,
        Self::WebSearch,
        Self::Home,
        Self::WebRefresh,
        Self::WebStop,
        Self::WebForward,
        Self::WebBack,
    ];

    /// Returns the wire `code` (`1..=16`) used by `MOUSE_KEY_TYPE_MEDIA`.
    #[must_use]
    pub const fn wire_code(self) -> u8 {
        match self {
            Self::Mute => 1,
            Self::VolumeUp => 2,
            Self::VolumeDown => 3,
            Self::PlayPause => 4,
            Self::Stop => 5,
            Self::Previous => 6,
            Self::Next => 7,
            Self::Email => 8,
            Self::Calculator => 9,
            Self::MyComputer => 10,
            Self::WebSearch => 11,
            Self::Home => 12,
            Self::WebRefresh => 13,
            Self::WebStop => 14,
            Self::WebForward => 15,
            Self::WebBack => 16,
        }
    }

    /// Parses the `MOUSE_KEY_TYPE_MEDIA` wire code (`1..=16`).
    #[must_use]
    pub const fn from_wire_code(code: u8) -> Option<Self> {
        match code {
            1 => Some(Self::Mute),
            2 => Some(Self::VolumeUp),
            3 => Some(Self::VolumeDown),
            4 => Some(Self::PlayPause),
            5 => Some(Self::Stop),
            6 => Some(Self::Previous),
            7 => Some(Self::Next),
            8 => Some(Self::Email),
            9 => Some(Self::Calculator),
            10 => Some(Self::MyComputer),
            11 => Some(Self::WebSearch),
            12 => Some(Self::Home),
            13 => Some(Self::WebRefresh),
            14 => Some(Self::WebStop),
            15 => Some(Self::WebForward),
            16 => Some(Self::WebBack),
            _ => None,
        }
    }
}

/// Keyboard modifiers held during a [`KeyCombo`].
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default, Serialize, Deserialize)]
pub struct Modifiers {
    /// Left or right Control.
    pub ctrl: bool,
    /// Left or right Shift.
    pub shift: bool,
    /// Left or right Alt.
    pub alt: bool,
    /// Left or right GUI / Super / Win.
    pub gui: bool,
}

impl Modifiers {
    /// No modifiers.
    pub const NONE: Self = Self {
        ctrl: false,
        shift: false,
        alt: false,
        gui: false,
    };

    /// Packs the modifiers into a four-bit mask.
    #[must_use]
    pub const fn bits(self) -> u8 {
        (self.ctrl as u8)
            | ((self.shift as u8) << 1)
            | ((self.alt as u8) << 2)
            | ((self.gui as u8) << 3)
    }

    /// Unpacks a four-bit mask.
    #[must_use]
    pub const fn from_bits(bits: u8) -> Self {
        Self {
            ctrl: bits & 0b0001 != 0,
            shift: bits & 0b0010 != 0,
            alt: bits & 0b0100 != 0,
            gui: bits & 0b1000 != 0,
        }
    }

    /// Encodes up to two active modifiers into the `(vk1, vk2)` HID scan-code pair.
    #[must_use]
    pub const fn to_wire_vk_pair(self) -> (u8, u8) {
        let mut vks = [0u8; 2];
        let mut count = 0usize;
        if self.ctrl && count < 2 {
            vks[count] = MOD_LCTRL;
            count += 1;
        }
        if self.shift && count < 2 {
            vks[count] = MOD_LSHIFT;
            count += 1;
        }
        if self.alt && count < 2 {
            vks[count] = MOD_LALT;
            count += 1;
        }
        if self.gui && count < 2 {
            vks[count] = MOD_LMETA;
        }
        (vks[0], vks[1])
    }

    /// Decodes the `(vk1, vk2)` HID scan-code bytes into [`Modifiers`].
    #[must_use]
    pub const fn from_wire_vk_pair(vk1: u8, vk2: u8) -> Self {
        Self {
            ctrl: matches!(vk1, 0xE0 | 0xE4) || matches!(vk2, 0xE0 | 0xE4),
            shift: matches!(vk1, 0xE1 | 0xE5) || matches!(vk2, 0xE1 | 0xE5),
            alt: matches!(vk1, 0xE2 | 0xE6) || matches!(vk2, 0xE2 | 0xE6),
            gui: matches!(vk1, 0xE3 | 0xE7) || matches!(vk2, 0xE3 | 0xE7),
        }
    }
}

/// A keyboard key combination expressed as a USB HID Keyboard usage ID plus modifiers.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct KeyCombo {
    /// Modifier keys held while `usage` is pressed (max 2 carried on wire).
    pub modifiers: Modifiers,
    /// USB HID Keyboard/Keypad usage identifier (`SC_KEY_*`, e.g. `0x04` = `A`).
    pub usage: u8,
}

/// Returns a short display label for a USB HID keyboard usage ID.
#[must_use]
pub fn hid_usage_label(usage: u8) -> String {
    match usage {
        0x00 => "None".to_owned(),
        0x04..=0x1D => {
            let ch = (b'A' + (usage - 0x04)) as char;
            ch.to_string()
        }
        0x1E..=0x26 => ((b'1' + (usage - 0x1E)) as char).to_string(),
        0x27 => "0".to_owned(),
        0x28 => "Enter".to_owned(),
        0x29 => "Esc".to_owned(),
        0x2A => "Backspace".to_owned(),
        0x2B => "Tab".to_owned(),
        0x2C => "Space".to_owned(),
        0x2D => "-".to_owned(),
        0x2E => "=".to_owned(),
        0x2F => "[".to_owned(),
        0x30 => "]".to_owned(),
        0x31 => "\\".to_owned(),
        0x33 => ";".to_owned(),
        0x34 => "'".to_owned(),
        0x35 => "`".to_owned(),
        0x36 => ",".to_owned(),
        0x37 => ".".to_owned(),
        0x38 => "/".to_owned(),
        0x39 => "Caps Lock".to_owned(),
        0x3A..=0x45 => format!("F{}", usage - 0x3A + 1),
        0x46 => "Print Screen".to_owned(),
        0x47 => "Scroll Lock".to_owned(),
        0x48 => "Pause".to_owned(),
        0x49 => "Insert".to_owned(),
        0x4A => "Home".to_owned(),
        0x4B => "Page Up".to_owned(),
        0x4C => "Delete".to_owned(),
        0x4D => "End".to_owned(),
        0x4E => "Page Down".to_owned(),
        0x4F => "Right".to_owned(),
        0x50 => "Left".to_owned(),
        0x51 => "Down".to_owned(),
        0x52 => "Up".to_owned(),
        other => format!("Key 0x{other:02X}"),
    }
}

/// Common USB HID keyboard usage IDs offered by UI key selectors.
pub const COMMON_HID_KEYS: &[u8] = &[
    0x04, 0x05, 0x06, 0x07, 0x08, 0x09, 0x0A, 0x0B, 0x0C, 0x0D, 0x0E, 0x0F, 0x10, 0x11, 0x12, 0x13,
    0x14, 0x15, 0x16, 0x17, 0x18, 0x19, 0x1A, 0x1B, 0x1C, 0x1D, // A..Z
    0x1E, 0x1F, 0x20, 0x21, 0x22, 0x23, 0x24, 0x25, 0x26, 0x27, // 1..0
    0x28, 0x29, 0x2A, 0x2B, 0x2C, // Enter, Esc, Backspace, Tab, Space
    0x3A, 0x3B, 0x3C, 0x3D, 0x3E, 0x3F, 0x40, 0x41, 0x42, 0x43, 0x44, 0x45, // F1..F12
    0x49, 0x4A, 0x4B, 0x4C, 0x4D, 0x4E, // Ins, Home, PgUp, Del, End, PgDn
    0x52, 0x51, 0x50, 0x4F, // Arrows: Up, Down, Left, Right
];

/// A single button assignment.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum Action {
    /// The button is disabled (`FUNCTION_NONE` / `SC_KEY_NONE`).
    Disabled,
    /// Emits a mouse button.
    Mouse(MouseButton),
    /// Emits a scroll event.
    Scroll(ScrollDirection),
    /// Advances to the next DPI stage (`FUNCTION_NEXT_CPI`).
    DpiUp,
    /// Steps back to the previous DPI stage (`FUNCTION_PREVIOUS_CPI`).
    DpiDown,
    /// Cycles through the DPI stages (`FUNCTION_TOGGLE_CPI`).
    DpiCycle,
    /// Increases CPI by one sensor step (`FUNCTION_NEXT_STEP_CPI`).
    DpiStepUp,
    /// Decreases CPI by one sensor step (`FUNCTION_PREVIOUS_STEP_CPI`).
    DpiStepDown,
    /// Temporary sniper CPI while button is held (`FUNCTION_PRESS_CPI`).
    DpiLock {
        /// Hold CPI value in counts per inch.
        cpi: u16,
    },
    /// Switches to the next software profile (host/UI concept; unmapped on device RAM).
    ProfileNext,
    /// Switches to the previous software profile (host/UI concept; unmapped on device RAM).
    ProfilePrev,
    /// Switches to a specific onboard memory slot (`FUNCTION_CHOOSE_ONBOARD`).
    OnboardSlot {
        /// Zero-based slot index.
        slot: u8,
    },
    /// Toggles onboard profile mode (`FUNCTION_TOGGLE_ONBOARD`).
    OnboardToggle,
    /// Cycles to the next onboard slot (`FUNCTION_NEXT_ONBOARD`).
    OnboardNext,
    /// Cycles to the previous onboard slot (`FUNCTION_PREVIOUS_ONBOARD`).
    OnboardPrev,
    /// Flashes the battery indicator LED (`FUNCTION_SHOW_POWER`).
    ShowPower,
    /// Emits a consumer-control media key (`MOUSE_KEY_TYPE_MEDIA`).
    Media(MediaKey),
    /// Emits a keyboard key combination (`MOUSE_KEY_TYPE_KBD`).
    Key(KeyCombo),
    /// Plays a stored multi-step macro (`CFG.MACRO 0x05`).
    Macro {
        /// Identifier matching [`crate::macros::MacroDef::id`].
        id: u32,
    },
}

impl Action {
    /// Encodes this action for `trigger_ids` into wire `CMD_CONFIG` frames (`0x16` / `0x18`),
    /// resolving any [`Action::Macro`] against `macros`.
    #[must_use]
    pub fn to_config_frames_with_macros(
        self,
        trigger_ids: &[u8],
        cpi_step: u16,
        macros: &[crate::macros::MacroDef],
    ) -> Vec<Frame> {
        if let Self::Macro { id } = self {
            return macros
                .iter()
                .find(|m| m.id == id)
                .map(|m| m.to_config_frames(trigger_ids))
                .unwrap_or_default();
        }
        self.to_config_frames(trigger_ids, cpi_step)
    }

    /// Encodes this action for `trigger_ids` into wire `CMD_CONFIG` frames (`0x16` / `0x18`).
    ///
    /// Returns an empty vector for host-only actions (`ProfileNext`, `ProfilePrev`) or unresolved macros.
    #[must_use]
    pub fn to_config_frames(self, trigger_ids: &[u8], cpi_step: u16) -> Vec<Frame> {
        if trigger_ids.is_empty() || trigger_ids.len() > 2 {
            return Vec::new();
        }
        match self {
            Self::Disabled => vec![build_mouse_key_frame(
                trigger_ids,
                0,
                MouseKeyType::Kbd,
                0,
                0,
            )],
            Self::Mouse(button) => vec![build_mouse_key_frame(
                trigger_ids,
                0,
                MouseKeyType::Mkey,
                button.wire_code(),
                0,
            )],
            Self::Scroll(dir) => {
                let (kind, code) = dir.to_wire();
                vec![build_mouse_key_frame(trigger_ids, 0, kind, code, 0)]
            }
            Self::Media(key) => vec![build_mouse_key_frame(
                trigger_ids,
                0,
                MouseKeyType::Media,
                key.wire_code(),
                0,
            )],
            Self::Key(combo) => {
                let (vk1, vk2) = combo.modifiers.to_wire_vk_pair();
                vec![build_mouse_key_frame(
                    trigger_ids,
                    vk1,
                    MouseKeyType::Kbd,
                    combo.usage,
                    vk2,
                )]
            }
            Self::DpiCycle => vec![build_mouse_function_frame(
                trigger_ids,
                TOUCH_TYPE_PRESS,
                function_id::TOGGLE_CPI,
                0,
            )],
            Self::DpiUp => vec![build_mouse_function_frame(
                trigger_ids,
                TOUCH_TYPE_PRESS,
                function_id::NEXT_CPI,
                0,
            )],
            Self::DpiDown => vec![build_mouse_function_frame(
                trigger_ids,
                TOUCH_TYPE_PRESS,
                function_id::PREVIOUS_CPI,
                0,
            )],
            Self::DpiStepUp => vec![build_mouse_function_frame(
                trigger_ids,
                TOUCH_TYPE_PRESS,
                function_id::NEXT_STEP_CPI,
                0,
            )],
            Self::DpiStepDown => vec![build_mouse_function_frame(
                trigger_ids,
                TOUCH_TYPE_PRESS,
                function_id::PREVIOUS_STEP_CPI,
                0,
            )],
            Self::DpiLock { cpi } => {
                let step = cpi_step.max(1);
                let data = cpi / step;
                vec![
                    build_mouse_function_frame(
                        trigger_ids,
                        TOUCH_TYPE_PRESS,
                        function_id::PRESS_CPI,
                        data,
                    ),
                    build_mouse_function_frame(
                        trigger_ids,
                        TOUCH_TYPE_RELEASE,
                        function_id::PRESS_CPI,
                        0,
                    ),
                ]
            }
            Self::OnboardToggle => vec![build_mouse_function_frame(
                trigger_ids,
                TOUCH_TYPE_PRESS,
                function_id::TOGGLE_ONBOARD,
                0,
            )],
            Self::OnboardNext => vec![build_mouse_function_frame(
                trigger_ids,
                TOUCH_TYPE_PRESS,
                function_id::NEXT_ONBOARD,
                0,
            )],
            Self::OnboardPrev => vec![build_mouse_function_frame(
                trigger_ids,
                TOUCH_TYPE_PRESS,
                function_id::PREVIOUS_ONBOARD,
                0,
            )],
            Self::OnboardSlot { slot } => vec![build_mouse_function_frame(
                trigger_ids,
                TOUCH_TYPE_PRESS,
                function_id::CHOOSE_ONBOARD,
                u16::from(slot),
            )],
            Self::ShowPower => vec![build_mouse_function_frame(
                trigger_ids,
                TOUCH_TYPE_PRESS,
                function_id::SHOW_POWER,
                0,
            )],
            Self::ProfileNext | Self::ProfilePrev | Self::Macro { .. } => Vec::new(),
        }
    }
}

fn build_mouse_key_frame(
    trigger_ids: &[u8],
    vk1: u8,
    key_type: MouseKeyType,
    code: u8,
    vk2: u8,
) -> Frame {
    let mut data = Vec::with_capacity(6 + trigger_ids.len());
    data.push(trigger_ids.len() as u8);
    data.extend_from_slice(trigger_ids);
    data.push(vk1);
    data.push(key_type as u8);
    data.push(code);
    data.push(vk2);
    data.push(0x00);
    Frame::config(CfgId::MouseKey, &data)
}

fn build_mouse_function_frame(
    trigger_ids: &[u8],
    touch_type: u8,
    func_id: u8,
    data_val: u16,
) -> Frame {
    let mut data = Vec::with_capacity(8 + trigger_ids.len());
    data.push(trigger_ids.len() as u8);
    data.extend_from_slice(trigger_ids);
    data.push(touch_type);
    data.push(func_id);
    data.extend_from_slice(&data_val.to_le_bytes());
    data.push(0x00); // reserved
    data.extend_from_slice(&0u16.to_le_bytes()); // text_len = 0
    Frame::config(CfgId::MouseFunction, &data)
}

/// Decodes one `CFG.MOUSE_KEY (0x16)` or `CFG.MOUSE_FUNCTION (0x18)` payload
/// (starting after the `cfg_id` byte) into `(trigger_ids, Action)`.
///
/// Matches `add_key_info()` in `RAWM HUBv3.0 beta`. Returns `Ok(None)` for
/// trailing release halves (such as `TOUCH_TYPE_RELEASE` for `PRESS_CPI`) or
/// unrecognized function IDs so read-back ignores benign metadata safely.
///
/// # Errors
///
/// Returns [`Error::PayloadTooShort`] or [`Error::InvalidValue`] if malformed.
pub fn decode_key_config_payload(
    cfg: CfgId,
    data: &[u8],
    cpi_step: u16,
) -> Result<Option<(Vec<u8>, Action)>> {
    if data.is_empty() {
        return Err(Error::PayloadTooShort {
            expected: 1,
            actual: 0,
        });
    }
    let key_len = usize::from(data[0]);
    if key_len == 0 || key_len > 2 {
        return Ok(None);
    }
    if data.len() < 1 + key_len {
        return Err(Error::PayloadTooShort {
            expected: 1 + key_len,
            actual: data.len(),
        });
    }
    let triggers = data[1..1 + key_len].to_vec();
    let rest = &data[1 + key_len..];

    match cfg {
        CfgId::MouseKey => {
            if rest.len() < 3 {
                return Err(Error::PayloadTooShort {
                    expected: 1 + key_len + 3,
                    actual: data.len(),
                });
            }
            let vk1 = rest[0];
            let kind_raw = rest[1];
            let code = rest[2];
            let vk2 = rest.get(3).copied().unwrap_or(0);
            let modifiers = Modifiers::from_wire_vk_pair(vk1, vk2);
            let Some(kind) = MouseKeyType::from_u8(kind_raw) else {
                return Ok(None);
            };
            let action = match kind {
                MouseKeyType::Kbd => {
                    if code == 0 && vk1 == 0 && vk2 == 0 {
                        Action::Disabled
                    } else {
                        Action::Key(KeyCombo {
                            modifiers,
                            usage: code,
                        })
                    }
                }
                MouseKeyType::Mkey => {
                    let Some(btn) = MouseButton::from_wire_code(code) else {
                        return Ok(None);
                    };
                    Action::Mouse(btn)
                }
                MouseKeyType::Wheel | MouseKeyType::AcPan => {
                    let Some(dir) = ScrollDirection::from_wire(kind, code) else {
                        return Ok(None);
                    };
                    Action::Scroll(dir)
                }
                MouseKeyType::Media => {
                    let Some(media) = MediaKey::from_wire_code(code) else {
                        return Ok(None);
                    };
                    Action::Media(media)
                }
                MouseKeyType::Move | MouseKeyType::Position => return Ok(None),
            };
            Ok(Some((triggers, action)))
        }
        CfgId::MouseFunction => {
            if rest.len() < 3 {
                return Err(Error::PayloadTooShort {
                    expected: 1 + key_len + 3,
                    actual: data.len(),
                });
            }
            let touch_type = rest[0];
            let func_id = rest[1];
            let data_lo = rest[2];
            let data_hi = rest.get(3).copied().unwrap_or(0);
            let data_val = u16::from_le_bytes([data_lo, data_hi]);
            if func_id == function_id::PRESS_CPI && touch_type != TOUCH_TYPE_PRESS {
                return Ok(None);
            }
            let action = match func_id {
                function_id::NONE => Action::Disabled,
                function_id::TOGGLE_CPI => Action::DpiCycle,
                function_id::NEXT_CPI => Action::DpiUp,
                function_id::PREVIOUS_CPI => Action::DpiDown,
                function_id::PRESS_CPI => Action::DpiLock {
                    cpi: data_val.saturating_mul(cpi_step.max(1)),
                },
                function_id::NEXT_STEP_CPI => Action::DpiStepUp,
                function_id::PREVIOUS_STEP_CPI => Action::DpiStepDown,
                function_id::SHOW_POWER => Action::ShowPower,
                function_id::TOGGLE_ONBOARD => Action::OnboardToggle,
                function_id::NEXT_ONBOARD => Action::OnboardNext,
                function_id::PREVIOUS_ONBOARD => Action::OnboardPrev,
                function_id::CHOOSE_ONBOARD => Action::OnboardSlot {
                    slot: u8::try_from(data_val).unwrap_or(0),
                },
                _ => return Ok(None),
            };
            Ok(Some((triggers, action)))
        }
        _ => Ok(None),
    }
}

/// Decodes a `NOTIFY 0x14` entry frame (`raw_frame` bytes) into `(trigger_ids, Action)`.
///
/// # Errors
///
/// Returns [`Error::FrameTooShort`] or payload errors when the entry frame is truncated.
pub fn decode_notify_entry(raw_frame: &[u8], cpi_step: u16) -> Result<Option<(Vec<u8>, Action)>> {
    let frame = Frame::decode(raw_frame)?;
    if frame.cmd != Cmd::Config {
        return Ok(None);
    }
    let Some(cfg) = frame.cfg_id() else {
        return Ok(None);
    };
    decode_key_config_payload(cfg, &frame.payload[1..], cpi_step)
}

/// The button assignment table of a mouse (`M1`..`M8`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct MouseKeyMap {
    /// Assignments for `M1`..`M8`.
    pub buttons: [Action; MAX_BUTTONS],
}

impl Default for MouseKeyMap {
    fn default() -> Self {
        Self {
            buttons: [
                Action::Mouse(MouseButton::Left),
                Action::Mouse(MouseButton::Right),
                Action::Mouse(MouseButton::Middle),
                Action::Mouse(MouseButton::Back),
                Action::Mouse(MouseButton::Forward),
                Action::DpiCycle,
                Action::Disabled,
                Action::Disabled,
            ],
        }
    }
}

impl MouseKeyMap {
    /// Applies one decoded `(trigger_ids, Action)` entry into the matching button slot.
    pub fn apply_wire_binding(&mut self, trigger_ids: &[u8], action: Action) {
        if trigger_ids.len() == 1
            && let Some(idx) = trigger_id_to_button_index(trigger_ids[0])
        {
            self.buttons[idx] = action;
        }
    }

    /// Returns `true` when at least one button in `0..button_count` maps to [`MouseButton::Left`].
    #[must_use]
    pub fn has_left_click(&self, button_count: usize) -> bool {
        let count = button_count.min(MAX_BUTTONS);
        self.buttons[..count]
            .iter()
            .any(|action| matches!(action, Action::Mouse(MouseButton::Left)))
    }

    /// Builds the `CMD_CONFIG` sequence (`0x03` optional reset + `0x16`/`0x18`/`0x05` per button)
    /// resolving any `Action::Macro` against `macros`.
    #[must_use]
    pub fn to_config_frames_with_macros(
        self,
        button_count: usize,
        cpi_step: u16,
        include_reset: bool,
        macros: &[crate::macros::MacroDef],
    ) -> Vec<Frame> {
        let count = button_count.min(MAX_BUTTONS);
        let mut frames = Vec::with_capacity(count + usize::from(include_reset));
        if include_reset {
            frames.push(Frame::reset_keys());
        }
        for (idx, action) in self.buttons[..count].iter().enumerate() {
            if let Some(tid) = button_trigger_id(idx) {
                frames.extend(action.to_config_frames_with_macros(&[tid], cpi_step, macros));
            }
        }
        frames
    }

    /// Builds the `CMD_CONFIG` sequence (`0x03` optional reset + `0x16`/`0x18` per button)
    /// for `button_count` buttons (`M1..M{button_count}`).
    #[must_use]
    pub fn to_config_frames(
        self,
        button_count: usize,
        cpi_step: u16,
        include_reset: bool,
    ) -> Vec<Frame> {
        self.to_config_frames_with_macros(button_count, cpi_step, include_reset, &[])
    }

    /// Builds the wire frame(s) for a single button index (`0 => M1`) without `CFG.RESET`.
    #[must_use]
    pub fn single_button_frames(self, button_index: usize, cpi_step: u16) -> Vec<Frame> {
        let Some(action) = self.buttons.get(button_index).copied() else {
            return Vec::new();
        };
        let Some(tid) = button_trigger_id(button_index) else {
            return Vec::new();
        };
        action.to_config_frames(&[tid], cpi_step)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn mouse_key_0x16_byte_vectors_round_trip() {
        // Remap M6 (0x0F) -> Middle click (MKEY = 0x01, code = 0x03)
        let frames = Action::Mouse(MouseButton::Middle).to_config_frames(&[0x0F], 50);
        assert_eq!(frames.len(), 1);
        let encoded = frames[0].encode().expect("encodes");
        assert_eq!(
            encoded,
            vec![0x03, 0x0A, 0x16, 0x01, 0x0F, 0x00, 0x01, 0x03, 0x00, 0x00]
        );
        let decoded = decode_notify_entry(&encoded, 50)
            .expect("decodes")
            .expect("present");
        assert_eq!(decoded, (vec![0x0F], Action::Mouse(MouseButton::Middle)));

        // Remap M5 (0x0E) -> Ctrl + Shift + C (vk1=0xE0, KBD=0x00, code=0x06, vk2=0xE1)
        let combo = Action::Key(KeyCombo {
            modifiers: Modifiers {
                ctrl: true,
                shift: true,
                alt: false,
                gui: false,
            },
            usage: 0x06,
        });
        let combo_encoded = combo.to_config_frames(&[0x0E], 50)[0]
            .encode()
            .expect("encodes");
        assert_eq!(
            combo_encoded,
            vec![0x03, 0x0A, 0x16, 0x01, 0x0E, 0xE0, 0x00, 0x06, 0xE1, 0x00]
        );
        assert_eq!(
            decode_notify_entry(&combo_encoded, 50).expect("decodes"),
            Some((vec![0x0E], combo))
        );

        // Remap M4 (0x0D) -> Volume Up (MEDIA=0x04, code=0x02)
        let media = Action::Media(MediaKey::VolumeUp);
        let media_encoded = media.to_config_frames(&[0x0D], 50)[0]
            .encode()
            .expect("encodes");
        assert_eq!(
            media_encoded,
            vec![0x03, 0x0A, 0x16, 0x01, 0x0D, 0x00, 0x04, 0x02, 0x00, 0x00]
        );
        assert_eq!(
            decode_notify_entry(&media_encoded, 50).expect("decodes"),
            Some((vec![0x0D], media))
        );

        // Scroll directions
        for dir in [
            ScrollDirection::Up,
            ScrollDirection::Down,
            ScrollDirection::Left,
            ScrollDirection::Right,
        ] {
            let f = Action::Scroll(dir).to_config_frames(&[0x0F], 50)[0]
                .encode()
                .expect("encodes");
            assert_eq!(
                decode_notify_entry(&f, 50).expect("decodes"),
                Some((vec![0x0F], Action::Scroll(dir)))
            );
        }
    }

    #[test]
    fn mouse_function_0x18_byte_vectors_round_trip() {
        // Remap M6 (0x0F) -> Next CPI stage (func_id = 0x02)
        let next_cpi = Action::DpiUp;
        let frames = next_cpi.to_config_frames(&[0x0F], 50);
        assert_eq!(frames.len(), 1);
        let encoded = frames[0].encode().expect("encodes");
        assert_eq!(
            encoded,
            vec![
                0x03,
                0x0C,
                0x18,
                0x01,
                0x0F,
                TOUCH_TYPE_PRESS,
                function_id::NEXT_CPI,
                0x00,
                0x00,
                0x00,
                0x00,
                0x00
            ]
        );
        assert_eq!(
            decode_notify_entry(&encoded, 50).expect("decodes"),
            Some((vec![0x0F], next_cpi))
        );

        // Press CPI (Sniper 400 DPI with step 50 => data = 8) emits Press + Release
        let sniper = Action::DpiLock { cpi: 400 };
        let sniper_frames = sniper.to_config_frames(&[0x0F], 50);
        assert_eq!(sniper_frames.len(), 2);
        let press_wire = sniper_frames[0].encode().expect("encodes");
        let release_wire = sniper_frames[1].encode().expect("encodes");
        assert_eq!(
            press_wire,
            vec![
                0x03,
                0x0C,
                0x18,
                0x01,
                0x0F,
                TOUCH_TYPE_PRESS,
                function_id::PRESS_CPI,
                0x08,
                0x00,
                0x00,
                0x00,
                0x00
            ]
        );
        assert_eq!(
            release_wire,
            vec![
                0x03,
                0x0C,
                0x18,
                0x01,
                0x0F,
                TOUCH_TYPE_RELEASE,
                function_id::PRESS_CPI,
                0x00,
                0x00,
                0x00,
                0x00,
                0x00
            ]
        );
        assert_eq!(
            decode_notify_entry(&press_wire, 50).expect("decodes"),
            Some((vec![0x0F], sniper))
        );
        assert_eq!(
            decode_notify_entry(&release_wire, 50).expect("decodes"),
            None
        );
    }

    #[test]
    fn default_map_sequence_and_safety_guard() {
        let mut map = MouseKeyMap::default();
        assert!(map.has_left_click(7));

        let frames = map.to_config_frames(7, 50, true);
        assert_eq!(frames.len(), 8); // 1 RESET + 7 buttons
        assert_eq!(frames[0], Frame::reset_keys());

        let mut decoded = MouseKeyMap::default();
        for f in &frames[1..] {
            let bytes = f.encode().expect("encodes");
            if let Some((triggers, action)) = decode_notify_entry(&bytes, 50).expect("decodes") {
                decoded.apply_wire_binding(&triggers, action);
            }
        }
        assert_eq!(decoded.buttons[..7], map.buttons[..7]);

        map.buttons[0] = Action::Mouse(MouseButton::Right);
        assert!(!map.has_left_click(7));
        map.buttons[5] = Action::Mouse(MouseButton::Left);
        assert!(map.has_left_click(7));
    }

    #[test]
    fn modifier_bits_round_trip() {
        for bits in 0u8..16 {
            assert_eq!(Modifiers::from_bits(bits).bits(), bits);
        }
    }
}
