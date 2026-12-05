//! Declarative capability matrix driving both the UI and the protocol layer.

use serde::{Deserialize, Serialize};

/// Physical button identifier used for normalized mouse map hotspots.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum ButtonId {
    /// Primary left click (`M1`).
    M1,
    /// Secondary right click (`M2`).
    M2,
    /// Wheel click (`M3`).
    M3,
    /// Side button (`M4`).
    M4,
    /// Side button (`M5`).
    M5,
    /// Top DPI / extra button (`M6`).
    M6,
    /// Bottom / extra button (`M7`).
    M7,
    /// Eighth button (`M8`).
    M8,
}

impl ButtonId {
    /// Returns the zero-based index (`0..=7`) matching [`crate::buttons::MouseKeyMap::buttons`].
    #[must_use]
    pub const fn index(self) -> usize {
        match self {
            Self::M1 => 0,
            Self::M2 => 1,
            Self::M3 => 2,
            Self::M4 => 3,
            Self::M5 => 4,
            Self::M6 => 5,
            Self::M7 => 6,
            Self::M8 => 7,
        }
    }

    /// Returns the short UI label (`M1`..`M8`).
    #[must_use]
    pub const fn label(self) -> &'static str {
        match self {
            Self::M1 => "M1",
            Self::M2 => "M2",
            Self::M3 => "M3",
            Self::M4 => "M4",
            Self::M5 => "M5",
            Self::M6 => "M6",
            Self::M7 => "M7",
            Self::M8 => "M8",
        }
    }
}

/// Reusable vector silhouette asset used by the interactive `Buttons` map.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum MouseSilhouette {
    /// No interactive SVG map mapped (UI expands assignment controls cleanly).
    None,
    /// Symmetric RAWM shell (`assets/mouse-sa-mh01.svg`).
    Symmetric,
}

/// Lift-off distance setting.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum Lod {
    /// Low lift-off distance.
    Low,
    /// Medium lift-off distance.
    Medium,
    /// High lift-off distance.
    High,
}

impl Lod {
    /// All values in ascending order.
    pub const ALL: [Self; 3] = [Self::Low, Self::Medium, Self::High];

    /// Returns the wire value.
    #[must_use]
    pub const fn as_u8(self) -> u8 {
        match self {
            Self::Low => 0,
            Self::Medium => 1,
            Self::High => 2,
        }
    }

    /// Parses the wire value.
    #[must_use]
    pub const fn from_u8(value: u8) -> Option<Self> {
        match value {
            0 => Some(Self::Low),
            1 => Some(Self::Medium),
            2 => Some(Self::High),
            _ => None,
        }
    }
}

/// Wireless power / response mode.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum PowerMode {
    /// Lowest power draw.
    Office,
    /// Low power.
    Lp,
    /// High power.
    Hp,
    /// Maximum responsiveness.
    GamingPlus,
}

impl PowerMode {
    /// All values in ascending order of responsiveness.
    pub const ALL: [Self; 4] = [Self::Office, Self::Lp, Self::Hp, Self::GamingPlus];

    /// Returns the wire value.
    #[must_use]
    pub const fn as_u8(self) -> u8 {
        match self {
            Self::Office => 0,
            Self::Lp => 1,
            Self::Hp => 2,
            Self::GamingPlus => 3,
        }
    }

    /// Parses the wire value.
    #[must_use]
    pub const fn from_u8(value: u8) -> Option<Self> {
        match value {
            0 => Some(Self::Office),
            1 => Some(Self::Lp),
            2 => Some(Self::Hp),
            3 => Some(Self::GamingPlus),
            _ => None,
        }
    }
}

/// DPI range and granularity of a device.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct DpiCapability {
    /// Number of configurable stages.
    pub stages: u8,
    /// Minimum DPI.
    pub min: u16,
    /// Maximum DPI.
    pub max: u16,
    /// Step granularity in DPI.
    pub step: u16,
    /// Whether X and Y can be configured independently.
    pub split_xy: bool,
}

impl DpiCapability {
    /// Clamps `dpi` into the supported range and snaps it to the step grid.
    #[must_use]
    pub fn clamp(&self, dpi: u16) -> u16 {
        let clamped = dpi.clamp(self.min, self.max);
        if self.step == 0 {
            return clamped;
        }
        let steps = u32::from(clamped - self.min) / u32::from(self.step);
        let snapped = u32::from(self.min) + steps * u32::from(self.step);
        u16::try_from(snapped.min(u32::from(self.max))).unwrap_or(self.max)
    }
}

/// Keyboard-only capabilities.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct KeyboardCapability {
    /// Number of keymap layers.
    pub layers: u8,
    /// Number of lighting zones (`0` means per-key).
    pub zones: u8,
    /// Magnetic switch actuation point configuration.
    pub actuation: bool,
    /// Rapid Trigger support.
    pub rapid_trigger: bool,
    /// Simultaneous opposite cardinal directions.
    pub socd: bool,
    /// Mod-Tap support.
    pub mod_tap: bool,
    /// Tap-Hold / `RS` support.
    pub tap_hold: bool,
    /// Dynamic keystroke support.
    pub dks: bool,
    /// Per-key RGB support.
    pub per_key_rgb: bool,
}

/// Everything the UI and the protocol layer need to know about a device.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct DeviceCapability {
    /// DPI range and granularity.
    pub dpi: DpiCapability,
    /// Supported polling rates in Hz.
    pub polling_rates: &'static [u16],
    /// Supported lift-off distances.
    pub lods: &'static [Lod],
    /// Number of remappable buttons.
    pub buttons: u8,
    /// Reusable vector mouse silhouette asset.
    pub silhouette: MouseSilhouette,
    /// Normalized `(0.0..=1.0)` clickable hotspot coordinates `(button, x, y)` in SVG space.
    pub button_hotspots: &'static [(ButtonId, f32, f32)],
    /// Whether the device has configurable lighting.
    pub lighting: bool,
    /// Number of onboard memory slots.
    pub onboard_slots: u8,
    /// Whether battery telemetry is available.
    pub battery: bool,
    /// Whether RSSI telemetry is available.
    pub rssi: bool,
    /// Motion Sync toggle.
    pub motion_sync: bool,
    /// Ripple Control toggle.
    pub ripple_control: bool,
    /// Angle Snapping toggle.
    pub angle_snapping: bool,
    /// Angle Tuning slider.
    pub angle_tuning: bool,
    /// Glass Mode toggle.
    pub glass_mode: bool,
    /// Supported power modes.
    pub power_modes: &'static [PowerMode],
    /// Sleep timer configuration.
    pub sleep_time: bool,
    /// Key debounce configuration.
    pub key_delay: bool,
    /// Keyboard-specific capabilities, `None` for mice.
    pub keyboard: Option<KeyboardCapability>,
}

impl DeviceCapability {
    /// Returns `true` when the device is a keyboard.
    #[must_use]
    pub const fn is_keyboard(&self) -> bool {
        self.keyboard.is_some()
    }

    /// Returns `true` when `rate` is a supported polling rate.
    #[must_use]
    pub fn supports_polling_rate(&self, rate: u16) -> bool {
        self.polling_rates.contains(&rate)
    }
}

/// Capability matrix of the RAWM SA-MH01 mouse (wired and 2.4G).
pub const SA_MH01: DeviceCapability = DeviceCapability {
    dpi: DpiCapability {
        stages: 8,
        min: 50,
        max: 26_000,
        step: 50,
        split_xy: true,
    },
    polling_rates: &[125, 250, 500, 1000],
    lods: &[Lod::Low, Lod::High],
    buttons: 7,
    silhouette: MouseSilhouette::Symmetric,
    button_hotspots: &[
        (ButtonId::M1, 0.32, 0.22),
        (ButtonId::M2, 0.68, 0.22),
        (ButtonId::M3, 0.50, 0.20),
        (ButtonId::M4, 0.18, 0.39),
        (ButtonId::M5, 0.18, 0.52),
        (ButtonId::M6, 0.50, 0.39),
        (ButtonId::M7, 0.50, 0.80),
    ],
    lighting: true,
    onboard_slots: 5,
    battery: true,
    rssi: true,
    motion_sync: true,
    ripple_control: true,
    angle_snapping: true,
    angle_tuning: true,
    glass_mode: false,
    power_modes: &PowerMode::ALL,
    sleep_time: true,
    key_delay: true,
    keyboard: None,
};

/// Capability matrix of the RAWM AK60 keyboard.
pub const AK60: DeviceCapability = DeviceCapability {
    dpi: DpiCapability {
        stages: 0,
        min: 0,
        max: 0,
        step: 0,
        split_xy: false,
    },
    polling_rates: &[125, 250, 500, 1000],
    lods: &[],
    buttons: 0,
    silhouette: MouseSilhouette::None,
    button_hotspots: &[],
    lighting: true,
    onboard_slots: 0,
    battery: false,
    rssi: false,
    motion_sync: false,
    ripple_control: false,
    angle_snapping: false,
    angle_tuning: false,
    glass_mode: false,
    power_modes: &[],
    sleep_time: false,
    key_delay: false,
    keyboard: Some(KeyboardCapability {
        layers: 2,
        zones: 0,
        actuation: true,
        rapid_trigger: true,
        socd: true,
        mod_tap: true,
        tap_hold: true,
        dks: true,
        per_key_rgb: true,
    }),
};

/// Capability matrix of the RAWM Z68A keyboard.
pub const Z68A: DeviceCapability = DeviceCapability {
    dpi: DpiCapability {
        stages: 0,
        min: 0,
        max: 0,
        step: 0,
        split_xy: false,
    },
    polling_rates: &[125, 250, 500, 1000],
    lods: &[],
    buttons: 0,
    silhouette: MouseSilhouette::None,
    button_hotspots: &[],
    lighting: true,
    onboard_slots: 0,
    battery: false,
    rssi: false,
    motion_sync: false,
    ripple_control: false,
    angle_snapping: false,
    angle_tuning: false,
    glass_mode: false,
    power_modes: &[],
    sleep_time: false,
    key_delay: false,
    keyboard: Some(KeyboardCapability {
        layers: 2,
        zones: 0,
        actuation: true,
        rapid_trigger: true,
        socd: true,
        mod_tap: true,
        tap_hold: true,
        dks: true,
        per_key_rgb: true,
    }),
};

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn dpi_clamps_and_snaps() {
        let dpi = SA_MH01.dpi;
        assert_eq!(dpi.clamp(10), 50);
        assert_eq!(dpi.clamp(u16::MAX), 26_000);
        assert_eq!(dpi.clamp(1234), 1200);
    }

    #[test]
    fn polling_rate_support() {
        assert!(SA_MH01.supports_polling_rate(1000));
        assert!(!SA_MH01.supports_polling_rate(8000));
    }

    #[test]
    fn keyboard_capabilities_are_present() {
        assert!(AK60.is_keyboard());
        assert!(!SA_MH01.is_keyboard());
        assert_eq!(AK60.keyboard.expect("keyboard").layers, 2);
    }
}
