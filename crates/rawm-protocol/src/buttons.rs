//! `CFG.MOUSE_KEY (0x16)` / `CFG.MOUSE_FUNCTION (0x18)` button remapping.
//!
//! Every button is encoded as a little-endian `u16` action code. The code
//! table is documented in `docs/protocol/buttons-and-functions.md` and marked
//! `inferred` where the vendor binary did not confirm it.

use serde::{Deserialize, Serialize};

use crate::{Error, Result};

/// Maximum number of remappable buttons in a single map.
pub const MAX_BUTTONS: usize = 8;

/// A physical mouse button.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum MouseButton {
    /// Primary button.
    Left,
    /// Secondary button.
    Right,
    /// Wheel click.
    Middle,
    /// Side button towards the user.
    Back,
    /// Side button away from the user.
    Forward,
}

impl MouseButton {
    /// Returns the wire code.
    #[must_use]
    pub const fn code(self) -> u16 {
        match self {
            Self::Left => 0x0001,
            Self::Right => 0x0002,
            Self::Middle => 0x0003,
            Self::Back => 0x0004,
            Self::Forward => 0x0005,
        }
    }

    /// Parses the wire code.
    #[must_use]
    pub const fn from_code(code: u16) -> Option<Self> {
        match code {
            0x0001 => Some(Self::Left),
            0x0002 => Some(Self::Right),
            0x0003 => Some(Self::Middle),
            0x0004 => Some(Self::Back),
            0x0005 => Some(Self::Forward),
            _ => None,
        }
    }
}

/// A scroll direction.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum ScrollDirection {
    /// Wheel up.
    Up,
    /// Wheel down.
    Down,
    /// Tilt left.
    Left,
    /// Tilt right.
    Right,
}

impl ScrollDirection {
    /// Returns the wire code.
    #[must_use]
    pub const fn code(self) -> u16 {
        match self {
            Self::Up => 0x0010,
            Self::Down => 0x0011,
            Self::Left => 0x0012,
            Self::Right => 0x0013,
        }
    }

    /// Parses the wire code.
    #[must_use]
    pub const fn from_code(code: u16) -> Option<Self> {
        match code {
            0x0010 => Some(Self::Up),
            0x0011 => Some(Self::Down),
            0x0012 => Some(Self::Left),
            0x0013 => Some(Self::Right),
            _ => None,
        }
    }
}

/// A consumer-control media key.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum MediaKey {
    /// Play / pause.
    PlayPause,
    /// Next track.
    Next,
    /// Previous track.
    Previous,
    /// Mute.
    Mute,
    /// Volume up.
    VolumeUp,
    /// Volume down.
    VolumeDown,
    /// Stop.
    Stop,
    /// Calculator.
    Calculator,
    /// Mail client.
    Email,
    /// Browser home.
    Home,
}

impl MediaKey {
    /// Every media key in wire-code order.
    pub const ALL: [Self; 10] = [
        Self::PlayPause,
        Self::Next,
        Self::Previous,
        Self::Mute,
        Self::VolumeUp,
        Self::VolumeDown,
        Self::Stop,
        Self::Calculator,
        Self::Email,
        Self::Home,
    ];

    /// Returns the wire code.
    #[must_use]
    pub const fn code(self) -> u16 {
        match self {
            Self::PlayPause => 0x0100,
            Self::Next => 0x0101,
            Self::Previous => 0x0102,
            Self::Mute => 0x0103,
            Self::VolumeUp => 0x0104,
            Self::VolumeDown => 0x0105,
            Self::Stop => 0x0106,
            Self::Calculator => 0x0107,
            Self::Email => 0x0108,
            Self::Home => 0x0109,
        }
    }

    /// Parses the wire code.
    #[must_use]
    pub const fn from_code(code: u16) -> Option<Self> {
        match code {
            0x0100 => Some(Self::PlayPause),
            0x0101 => Some(Self::Next),
            0x0102 => Some(Self::Previous),
            0x0103 => Some(Self::Mute),
            0x0104 => Some(Self::VolumeUp),
            0x0105 => Some(Self::VolumeDown),
            0x0106 => Some(Self::Stop),
            0x0107 => Some(Self::Calculator),
            0x0108 => Some(Self::Email),
            0x0109 => Some(Self::Home),
            _ => None,
        }
    }
}

/// Keyboard modifiers of a key combination.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default, Serialize, Deserialize)]
pub struct Modifiers {
    /// Left or right Control.
    pub ctrl: bool,
    /// Left or right Shift.
    pub shift: bool,
    /// Left or right Alt.
    pub alt: bool,
    /// Left or right GUI / Super.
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

    /// Packs the modifiers into a four-bit field.
    #[must_use]
    pub const fn bits(self) -> u8 {
        (self.ctrl as u8)
            | ((self.shift as u8) << 1)
            | ((self.alt as u8) << 2)
            | ((self.gui as u8) << 3)
    }

    /// Unpacks a four-bit field.
    #[must_use]
    pub const fn from_bits(bits: u8) -> Self {
        Self {
            ctrl: bits & 0b0001 != 0,
            shift: bits & 0b0010 != 0,
            alt: bits & 0b0100 != 0,
            gui: bits & 0b1000 != 0,
        }
    }
}

/// A keyboard key combination expressed as HID usage plus modifiers.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct KeyCombo {
    /// Modifier keys held while `usage` is pressed.
    pub modifiers: Modifiers,
    /// HID keyboard usage identifier.
    pub usage: u8,
}

/// A single button assignment.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum Action {
    /// The button does nothing.
    Disabled,
    /// Emits a mouse button.
    Mouse(MouseButton),
    /// Emits a scroll event.
    Scroll(ScrollDirection),
    /// Increases DPI by one stage.
    DpiUp,
    /// Decreases DPI by one stage.
    DpiDown,
    /// Cycles through the DPI stages.
    DpiCycle,
    /// Switches to the next software profile.
    ProfileNext,
    /// Switches to the previous software profile.
    ProfilePrev,
    /// Switches to an onboard memory slot.
    OnboardSlot {
        /// Zero-based slot index.
        slot: u8,
    },
    /// Emits a media key.
    Media(MediaKey),
    /// Emits a keyboard key combination.
    Key(KeyCombo),
}

impl Action {
    /// Encodes the action into its `u16` wire code.
    #[must_use]
    pub const fn to_code(self) -> u16 {
        match self {
            Self::Disabled => 0x0000,
            Self::Mouse(button) => button.code(),
            Self::Scroll(direction) => direction.code(),
            Self::DpiUp => 0x0020,
            Self::DpiDown => 0x0021,
            Self::DpiCycle => 0x0022,
            Self::ProfileNext => 0x0030,
            Self::ProfilePrev => 0x0031,
            Self::OnboardSlot { slot } => 0x0040 | (slot as u16 & 0x000F),
            Self::Media(key) => key.code(),
            Self::Key(combo) => {
                0x0200 | ((combo.modifiers.bits() as u16) << 8) | (combo.usage as u16)
            }
        }
    }

    /// Decodes an action from its `u16` wire code.
    #[must_use]
    pub const fn from_code(code: u16) -> Option<Self> {
        if code >= 0x0200 {
            return Some(Self::Key(KeyCombo {
                modifiers: Modifiers::from_bits(((code >> 8) & 0x0F) as u8),
                usage: (code & 0x00FF) as u8,
            }));
        }
        if let Some(button) = MouseButton::from_code(code) {
            return Some(Self::Mouse(button));
        }
        if let Some(direction) = ScrollDirection::from_code(code) {
            return Some(Self::Scroll(direction));
        }
        if let Some(key) = MediaKey::from_code(code) {
            return Some(Self::Media(key));
        }
        match code {
            0x0000 => Some(Self::Disabled),
            0x0020 => Some(Self::DpiUp),
            0x0021 => Some(Self::DpiDown),
            0x0022 => Some(Self::DpiCycle),
            0x0030 => Some(Self::ProfileNext),
            0x0031 => Some(Self::ProfilePrev),
            0x0040..=0x004F => Some(Self::OnboardSlot {
                slot: (code & 0x000F) as u8,
            }),
            _ => None,
        }
    }
}

/// The button assignment table of a mouse.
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
    /// Serializes the map into `MAX_BUTTONS * 2` little-endian bytes.
    #[must_use]
    pub fn to_bytes(self) -> [u8; MAX_BUTTONS * 2] {
        let mut out = [0u8; MAX_BUTTONS * 2];
        for (index, action) in self.buttons.iter().enumerate() {
            out[index * 2..index * 2 + 2].copy_from_slice(&action.to_code().to_le_bytes());
        }
        out
    }

    /// Parses the map from its wire representation.
    ///
    /// # Errors
    ///
    /// Returns [`Error::PayloadTooShort`] for a short buffer and
    /// [`Error::InvalidValue`] for an unknown action code.
    pub fn from_bytes(bytes: &[u8]) -> Result<Self> {
        if bytes.len() < MAX_BUTTONS * 2 {
            return Err(Error::PayloadTooShort {
                expected: MAX_BUTTONS * 2,
                actual: bytes.len(),
            });
        }
        let mut buttons = [Action::Disabled; MAX_BUTTONS];
        for (index, action) in buttons.iter_mut().enumerate() {
            let code = u16::from_le_bytes([bytes[index * 2], bytes[index * 2 + 1]]);
            *action = Action::from_code(code).ok_or(Error::InvalidValue {
                field: "action_code",
                value: i64::from(code),
            })?;
        }
        Ok(Self { buttons })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn default_map_round_trips() {
        let map = MouseKeyMap::default();
        assert_eq!(
            MouseKeyMap::from_bytes(&map.to_bytes()).expect("parses"),
            map
        );
    }

    #[test]
    fn every_action_round_trips() {
        let actions = [
            Action::Disabled,
            Action::Mouse(MouseButton::Left),
            Action::Mouse(MouseButton::Forward),
            Action::Scroll(ScrollDirection::Left),
            Action::DpiUp,
            Action::DpiDown,
            Action::DpiCycle,
            Action::ProfileNext,
            Action::ProfilePrev,
            Action::OnboardSlot { slot: 3 },
            Action::Media(MediaKey::VolumeUp),
            Action::Key(KeyCombo {
                modifiers: Modifiers {
                    ctrl: true,
                    shift: true,
                    alt: false,
                    gui: false,
                },
                usage: 0x04,
            }),
        ];
        for action in actions {
            assert_eq!(Action::from_code(action.to_code()), Some(action));
        }
    }

    #[test]
    fn unknown_code_is_rejected() {
        assert_eq!(Action::from_code(0x00FF), None);
        let mut bytes = [0u8; MAX_BUTTONS * 2];
        bytes[0] = 0xFF;
        bytes[1] = 0x00;
        assert!(matches!(
            MouseKeyMap::from_bytes(&bytes),
            Err(Error::InvalidValue { .. })
        ));
    }

    #[test]
    fn modifier_bits_round_trip() {
        for bits in 0u8..16 {
            assert_eq!(Modifiers::from_bits(bits).bits(), bits);
        }
    }
}
