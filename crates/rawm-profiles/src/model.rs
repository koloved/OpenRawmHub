//! Persisted data model: profiles, rules and application configuration.

use rawm_protocol::buttons::MouseKeyMap;
use rawm_protocol::color::Rgb;
use rawm_protocol::macros::MacroDef;
use rawm_protocol::mouse::MouseParam;
use serde::{Deserialize, Serialize};

/// UI theme selection.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Theme {
    /// Follow the operating system.
    #[default]
    System,
    /// Always light.
    Light,
    /// Always dark.
    Dark,
}

/// UI language selection.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Language {
    /// Follow the operating system.
    #[default]
    System,
    /// English.
    En,
    /// Russian.
    Ru,
}

/// Lighting configuration of a mouse.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct Lighting {
    /// Lighting mode (`0` Off, `1` Customize, `2` Loop, `3` DPI levels).
    pub mode: u8,
    /// Base colour (quantized to the 3-bit hardware RGB palette).
    pub color: Rgb,
    /// Brightness, `0..=100`.
    pub brightness: u8,
    /// Animation speed, `0..=100`.
    pub speed: u8,
    /// Automatically turns lighting off when the mouse is idle (`0x20` bit).
    #[serde(default)]
    pub auto_off: bool,
}

impl Default for Lighting {
    fn default() -> Self {
        Self {
            mode: 2,
            color: Rgb::new(0x1E, 0x90, 0xFF),
            brightness: 80,
            speed: 50,
            auto_off: true,
        }
    }
}

impl Lighting {
    /// Converts `self.color` into the closest 3-bit hardware RGB mask (`R=4, G=2, B=1`).
    #[must_use]
    pub const fn color_bits(self) -> u8 {
        let mut best_bits = 0u8;
        let mut best_dist = u32::MAX;
        let mut bits = 0u8;
        while bits < 8 {
            let swatch = Self::rgb_from_bits(bits);
            let dr = self.color.r as i32 - swatch.r as i32;
            let dg = self.color.g as i32 - swatch.g as i32;
            let db = self.color.b as i32 - swatch.b as i32;
            let dist = (dr * dr + dg * dg + db * db) as u32;
            if dist < best_dist {
                best_dist = dist;
                best_bits = bits;
            }
            bits += 1;
        }
        best_bits
    }

    /// Maps a 3-bit hardware RGB mask (`0..=7`) to an [`Rgb`] swatch.
    #[must_use]
    pub const fn rgb_from_bits(bits: u8) -> Rgb {
        match bits & 0x07 {
            7 => Rgb::new(0xF5, 0xF7, 0xFA), // White
            4 => Rgb::new(0xFF, 0x4D, 0x4F), // Red
            2 => Rgb::new(0x34, 0xD3, 0x99), // Green
            1 => Rgb::new(0x1E, 0x90, 0xFF), // Blue
            6 => Rgb::new(0xFA, 0xCC, 0x15), // Yellow
            5 => Rgb::new(0xD9, 0x46, 0xEF), // Magenta
            3 => Rgb::new(0x22, 0xD3, 0xEE), // Cyan
            _ => Rgb::new(0x1A, 0x1F, 0x24), // Off
        }
    }

    /// Encodes mode, 3-bit colour, and idle auto-off into the wire `light_byte`.
    #[must_use]
    pub const fn to_light_byte(self) -> u8 {
        let auto = if self.auto_off { 0x20 } else { 0 };
        match self.mode {
            0 => 0x00,
            1 => 0x08 | self.color_bits() | auto,
            3 => 0x18 | self.color_bits() | auto,
            _ => 0x48 | self.color_bits() | auto,
        }
    }

    /// Decodes a wire `light_byte` back into lighting mode, colour, and `auto_off`.
    pub fn apply_light_byte(&mut self, byte: u8) {
        self.auto_off = (byte & 0x20) != 0;
        self.mode = if (byte & 0x40) != 0 {
            2 // Loop
        } else if (byte & 0x10) != 0 {
            3 // DPI levels
        } else if (byte & 0x08) != 0 {
            1 // Customize
        } else {
            0 // Off
        };
        if (byte & 0x07) != 0 || self.mode == 1 {
            self.color = Self::rgb_from_bits(byte & 0x07);
        }
    }
}

/// Keyboard settings captured in a profile.
///
/// Only fields whose packet format is confirmed may ever be written to
/// hardware; the rest are stored so a future release can use them.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub struct KeyboardSettings {
    /// Active keymap layer.
    pub layer: u8,
    /// Actuation point in tenths of a millimetre.
    pub actuation: u8,
    /// Rapid Trigger enabled.
    pub rapid_trigger: bool,
    /// Rapid Trigger sensitivity.
    pub rapid_trigger_sensitivity: u8,
}

/// A complete device configuration snapshot.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Profile {
    /// Stable identifier, also the file stem.
    pub id: String,
    /// Human-readable name.
    pub name: String,
    /// Model identifier from [`rawm_protocol::device::DeviceModel::id`].
    pub model_id: String,
    /// Optional device serial the profile is bound to.
    #[serde(default)]
    pub device_serial: Option<String>,
    /// Mouse parameters, when the device is a mouse.
    #[serde(default)]
    pub mouse: Option<MouseParam>,
    /// Button map, when the device is a mouse.
    #[serde(default)]
    pub buttons: Option<MouseKeyMap>,
    /// Lighting, when the device supports it.
    #[serde(default)]
    pub lighting: Option<Lighting>,
    /// Sleep time in seconds, when configured.
    #[serde(default)]
    pub sleep_time: Option<u16>,
    /// Keyboard settings, when the device is a keyboard.
    #[serde(default)]
    pub keyboard: Option<KeyboardSettings>,
    /// Creation time as a Unix timestamp.
    #[serde(default)]
    pub created_unix: u64,
    /// Last modification time as a Unix timestamp.
    #[serde(default)]
    pub updated_unix: u64,
}

impl Profile {
    /// Creates an empty profile for `model_id`.
    #[must_use]
    pub fn new(
        id: impl Into<String>,
        name: impl Into<String>,
        model_id: impl Into<String>,
    ) -> Self {
        let now = unix_now();
        Self {
            id: id.into(),
            name: name.into(),
            model_id: model_id.into(),
            device_serial: None,
            mouse: None,
            buttons: None,
            lighting: None,
            sleep_time: None,
            keyboard: None,
            created_unix: now,
            updated_unix: now,
        }
    }

    /// Returns `true` when the profile carries mouse parameters.
    #[must_use]
    pub const fn is_mouse(&self) -> bool {
        self.mouse.is_some()
    }
}

/// How a rule decides that its application is active.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum TriggerMode {
    /// Active while the target process runs; reverts only after it exits.
    #[default]
    WhileProcessRunning,
    /// Active only while the target window has focus.
    FocusBased,
}

/// How a rule matches an application across platforms.
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
pub struct AppMatch {
    /// Executable stem or path (Windows and Linux process fallback).
    pub exe: String,
    /// Wayland `app_id` (Linux).
    #[serde(default)]
    pub app_id: Option<String>,
    /// macOS bundle identifier.
    #[serde(default)]
    pub bundle_id: Option<String>,
}

impl AppMatch {
    /// Creates a match from an executable name.
    #[must_use]
    pub fn from_exe(exe: impl Into<String>) -> Self {
        Self {
            exe: exe.into(),
            app_id: None,
            bundle_id: None,
        }
    }

    /// Returns `true` when `identity` matches this rule.
    #[must_use]
    pub fn matches(&self, identity: &crate::engine::AppIdentity) -> bool {
        if let (Some(expected), Some(actual)) = (&self.app_id, &identity.app_id)
            && expected.eq_ignore_ascii_case(actual)
        {
            return true;
        }
        if let (Some(expected), Some(actual)) = (&self.bundle_id, &identity.bundle_id)
            && expected.eq_ignore_ascii_case(actual)
        {
            return true;
        }
        if self.exe.is_empty() {
            return false;
        }
        let expected = normalize_exe(&self.exe);
        let actual = normalize_exe(&identity.exe);
        !actual.is_empty() && expected == actual
    }
}

fn normalize_exe(value: &str) -> String {
    let file = value
        .rsplit(['/', '\\'])
        .next()
        .unwrap_or(value)
        .to_ascii_lowercase();
    file.strip_suffix(".exe").unwrap_or(&file).to_owned()
}

/// A profile bound to a specific model inside a rule.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct RuleProfile {
    /// Model identifier the binding applies to.
    pub model_id: String,
    /// Profile identifier to activate.
    pub profile_id: String,
}

/// An auto-switch rule.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Rule {
    /// Stable identifier.
    pub id: String,
    /// Human-readable name.
    pub name: String,
    /// Whether the rule participates in evaluation.
    #[serde(default = "default_true")]
    pub enabled: bool,
    /// Trigger mode.
    #[serde(default)]
    pub trigger: TriggerMode,
    /// Application matcher.
    pub app: AppMatch,
    /// Per-model profile bindings.
    #[serde(default)]
    pub profiles: Vec<RuleProfile>,
}

impl Rule {
    /// Builds a rule with a generated identifier.
    ///
    /// The identifier is `<slug>-<unix seconds>`, which keeps it unique even
    /// when two rules share a name.
    #[must_use]
    pub fn new(
        name: impl Into<String>,
        exe: impl Into<String>,
        trigger: TriggerMode,
        binding: Option<RuleProfile>,
    ) -> Self {
        let name = name.into();
        let id = format!("{}-{}", slugify(&name), unix_now());
        Self {
            id,
            name,
            enabled: true,
            trigger,
            app: AppMatch::from_exe(exe),
            profiles: binding.into_iter().collect(),
        }
    }
}

const fn default_true() -> bool {
    true
}

/// Verbosity level for in-app debug capture and file logging.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum DebugMode {
    /// Only errors/warnings are written to the log file; UI Debug tab is off unless `--debug` is set.
    #[default]
    Off,
    /// Captures HID TX/RX frames and warnings/info events.
    Standard,
    /// Developer trace: captures raw HID packets, IPC calls, window/process watcher, rules, and all logs.
    Developer,
}

/// The persisted application configuration.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct AppConfig {
    /// Master switch for auto-profiles.
    #[serde(default = "default_true")]
    pub auto_profiles_enabled: bool,
    /// Profile applied when no rule matches.
    #[serde(default)]
    pub auto_profiles_default: Option<String>,
    /// Ordered rule list; order is the priority for `WhileProcessRunning`.
    #[serde(default)]
    pub rules: Vec<Rule>,
    /// Theme selection.
    #[serde(default)]
    pub theme: Theme,
    /// Language selection.
    #[serde(default)]
    pub language: Language,
    /// Accent colour.
    #[serde(default = "default_accent")]
    pub accent: Rgb,
    /// Launch the daemon at OS startup.
    #[serde(default)]
    pub launch_at_startup: bool,
    /// Start minimized to the tray.
    #[serde(default)]
    pub start_minimized: bool,
    /// Show toast notifications on profile switches.
    #[serde(default = "default_true")]
    pub notifications: bool,
    /// Pause auto-profiles from the tray.
    #[serde(default)]
    pub auto_profiles_paused: bool,
    /// Show the Debug packet-log tab in the sidebar.
    #[serde(default)]
    pub debug_tab: bool,
    /// Runtime diagnostic capture mode (`Off`, `Standard`, `Developer`).
    #[serde(default)]
    pub debug_mode: DebugMode,
    /// User-defined macro library referenced by button assignments (`Action::Macro`).
    #[serde(default)]
    pub macros: Vec<MacroDef>,
}

const fn default_accent() -> Rgb {
    Rgb::new(0x1E, 0x90, 0xFF)
}

impl Default for AppConfig {
    fn default() -> Self {
        Self {
            auto_profiles_enabled: true,
            auto_profiles_default: None,
            rules: Vec::new(),
            theme: Theme::System,
            language: Language::System,
            accent: default_accent(),
            launch_at_startup: false,
            start_minimized: false,
            notifications: true,
            auto_profiles_paused: false,
            debug_tab: false,
            debug_mode: DebugMode::Off,
            macros: Vec::new(),
        }
    }
}

impl AppConfig {
    /// Returns `true` when the engine should be running.
    #[must_use]
    pub fn engine_active(&self) -> bool {
        self.auto_profiles_enabled && !self.auto_profiles_paused && !self.rules.is_empty()
    }
}

/// Returns the current Unix timestamp in seconds.
#[must_use]
pub fn unix_now() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|duration| duration.as_secs())
        .unwrap_or(0)
}

/// Turns `name` into a filesystem-safe identifier.
#[must_use]
pub fn slugify(name: &str) -> String {
    let mut slug = String::with_capacity(name.len());
    let mut last_dash = true;
    for character in name.chars() {
        if character.is_ascii_alphanumeric() {
            slug.push(character.to_ascii_lowercase());
            last_dash = false;
        } else if !last_dash {
            slug.push('-');
            last_dash = true;
        }
    }
    let trimmed = slug.trim_matches('-').to_owned();
    if trimmed.is_empty() {
        "profile".to_owned()
    } else {
        trimmed
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::engine::AppIdentity;

    #[test]
    fn slugify_produces_safe_names() {
        assert_eq!(slugify("Gaming Mode"), "gaming-mode");
        assert_eq!(slugify("  CS2 / Ranked  "), "cs2-ranked");
        assert_eq!(slugify("!!!"), "profile");
        assert_eq!(slugify("Учёба"), "profile");
    }

    #[test]
    fn exe_matching_ignores_case_and_extension() {
        let matcher = AppMatch::from_exe("C:\\Games\\CS2.EXE");
        assert!(matcher.matches(&AppIdentity::from_exe("cs2.exe")));
        assert!(matcher.matches(&AppIdentity::from_exe("cs2")));
        assert!(!matcher.matches(&AppIdentity::from_exe("dota2.exe")));
    }

    #[test]
    fn app_id_matching_is_supported() {
        let matcher = AppMatch {
            exe: String::new(),
            app_id: Some("org.kde.konsole".to_owned()),
            bundle_id: None,
        };
        assert!(matcher.matches(&AppIdentity {
            exe: "konsole".to_owned(),
            app_id: Some("org.kde.konsole".to_owned()),
            bundle_id: None,
        }));
    }

    #[test]
    fn engine_is_inactive_without_rules() {
        assert!(!AppConfig::default().engine_active());
        let mut config = AppConfig::default();
        config.rules.push(Rule {
            id: "r1".to_owned(),
            name: "Rule".to_owned(),
            enabled: true,
            trigger: TriggerMode::FocusBased,
            app: AppMatch::from_exe("cs2"),
            profiles: Vec::new(),
        });
        assert!(config.engine_active());
        config.auto_profiles_paused = true;
        assert!(!config.engine_active());
    }

    #[test]
    fn config_round_trips_through_json() {
        let config = AppConfig::default();
        let json = serde_json::to_string(&config).expect("serialize");
        let decoded: AppConfig = serde_json::from_str(&json).expect("deserialize");
        assert_eq!(decoded, config);
    }

    #[test]
    fn profile_round_trips_through_json() {
        let mut profile = Profile::new("gaming", "Gaming", "sa-mh01-wired");
        profile.mouse = Some(MouseParam::default());
        profile.buttons = Some(MouseKeyMap::default());
        profile.lighting = Some(Lighting::default());
        let json = serde_json::to_string(&profile).expect("serialize");
        let decoded: Profile = serde_json::from_str(&json).expect("deserialize");
        assert_eq!(decoded, profile);
    }

    #[test]
    fn rule_new_generates_a_stable_identifier() {
        let rule = Rule::new(
            "Gaming Mode",
            "C:\\Games\\cs2.exe",
            TriggerMode::FocusBased,
            Some(RuleProfile {
                model_id: "sa-mh01-wired".to_owned(),
                profile_id: "gaming".to_owned(),
            }),
        );
        assert!(rule.id.starts_with("gaming-mode-"));
        assert!(rule.enabled);
        assert_eq!(rule.trigger, TriggerMode::FocusBased);
        assert_eq!(rule.profiles.len(), 1);
        assert!(rule.app.matches(&AppIdentity::from_exe("cs2")));
    }

    #[test]
    fn rule_new_without_binding_has_no_profiles() {
        let rule = Rule::new("Empty", "app", TriggerMode::WhileProcessRunning, None);
        assert!(rule.profiles.is_empty());
    }

    #[test]
    fn lighting_byte_round_trips() {
        let loop_blue = Lighting {
            mode: 2,
            color: Lighting::rgb_from_bits(1),
            brightness: 80,
            speed: 50,
            auto_off: true,
        };
        assert_eq!(loop_blue.to_light_byte(), 0x48 | 0x20 | 0x01);

        let custom_red = Lighting {
            mode: 1,
            color: Lighting::rgb_from_bits(4),
            brightness: 100,
            speed: 50,
            auto_off: false,
        };
        assert_eq!(custom_red.to_light_byte(), 0x08 | 0x04);

        let mut decoded = Lighting::default();
        decoded.apply_light_byte(custom_red.to_light_byte());
        assert_eq!(decoded.mode, 1);
        assert_eq!(decoded.color_bits(), 4);
        assert!(!decoded.auto_off);
    }
}
