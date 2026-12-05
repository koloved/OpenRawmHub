//! The `iced` settings window (`tiny-skia` software renderer, `~820×560`).
//!
//! Closing the window ends the `--ui` process completely, returning 100% of
//! GUI memory to the OS while the `--daemon` process remains in the tray.

mod dropdown;
mod style;

use std::fmt;
use std::time::{Duration, Instant};

use dropdown::dropdown;
use iced::futures::SinkExt;
use iced::mouse;
use iced::widget::{
    button, column, container, mouse_area, row, scrollable, stack, svg, text, text_input,
};
use iced::{
    Alignment, Background, Border, Color, Element, Event, Font, Length, Padding, Subscription,
    Task, Theme, border, clipboard, keyboard, stream, theme, window,
};
use rawm_platform::{
    AppPaths, DiscoveredApp, browse_executable, discover_installed_apps, system_prefers_dark,
};
use rawm_profiles::{
    AppConfig, DebugMode, Language, Lighting, Profile, Rule, RuleProfile, Theme as ThemeChoice,
    TriggerMode,
};
use rawm_protocol::buttons::{
    Action, COMMON_HID_KEYS, KeyCombo, MediaKey, Modifiers, MouseButton, MouseKeyMap,
    ScrollDirection, hid_usage_label,
};
use rawm_protocol::capability::{DeviceCapability, Lod, MouseSilhouette, PowerMode, SA_MH01};
use rawm_protocol::color::Rgb;
use rawm_protocol::device::{Transport, find_model_by_id};
use rawm_protocol::macros::{MacroDef, MacroStep, MacroTarget, MacroTrigger};
use rawm_protocol::mouse::MouseParam;

use crate::i18n::{Lang, translate};
use crate::ipc::{
    DaemonState, DeviceSnapshot, PacketDirection, PacketLogEntry, Request, Response, call,
};
use style::{
    ACCENT_PRESETS, Tokens, accent_button, card, compact_card, compact_toggle_button, divider,
    hspace, neutral_button, pill_badge, pill_toggle, segmented_button, sidebar_nav_button,
    stage_color, themed_slider, titlebar_button, toggle_row, vspace, with_tooltip,
};

const APP_SVG_BYTES: &[u8] = include_bytes!("../../../../assets/openrawmhub.svg");
const MOUSE_SA_MH01_SVG: &str = include_str!("../../../../assets/mouse-sa-mh01.svg");

fn build_light_mouse_svg() -> String {
    let mut svg_src = MOUSE_SA_MH01_SVG.to_owned();
    for (dark, light) in [
        ("#2D3340", "#E8ECF2"),
        ("#1E232D", "#DDE3EC"),
        ("#12151B", "#CFD6E2"),
        ("#3E4656", "#C8D0DC"),
        ("#1C2029", "#B8C2D0"),
        ("#343B4A", "#A8B2C2"),
        ("#2A303C", "#D5DCE6"),
        ("#475063", "#9AA4B5"),
        ("#0C0E13", "#7B8494"),
        ("#0D1016", "#CBD2DE"),
        ("#323846", "#9AA4B5"),
        ("#4E586C", "#8E98A8"),
        ("#141820", "#CFD6E2"),
    ] {
        svg_src = svg_src.replace(dark, light);
    }
    svg_src
}

/// Delay before slider / DPI edits flush to the daemon over IPC.
const UI_DEBOUNCE: Duration = Duration::from_millis(250);
const MIN_WIN_W: f32 = 820.0;
const MIN_WIN_H: f32 = 560.0;

/// Filter applied to the in-app Debug & Developer diagnostic view.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DebugFilter {
    All,
    Hid,
    Trace,
    Ipc,
    System,
}

impl DebugFilter {
    fn matches(self, dir: PacketDirection) -> bool {
        match self {
            Self::All => true,
            Self::Hid => matches!(dir, PacketDirection::Tx | PacketDirection::Rx),
            Self::Trace => matches!(dir, PacketDirection::Watcher | PacketDirection::Profile),
            Self::Ipc => matches!(dir, PacketDirection::Ipc),
            Self::System => matches!(dir, PacketDirection::System),
        }
    }
}

/// Active navigation section.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Tab {
    /// Performance dashboard (DPI, polling, LOD, power, sensor, timings).
    Performance,
    /// Button assignments.
    Buttons,
    /// Lighting mode & brightness.
    Lighting,
    /// Macro recorder & library.
    Macros,
    /// Software profiles & Titan-Control-style monitored applications.
    Profiles,
    /// Application preferences.
    Settings,
    /// Live HID TX/RX packet log.
    Debug,
}

impl Tab {
    const PRIMARY: [Self; 5] = [
        Self::Performance,
        Self::Buttons,
        Self::Lighting,
        Self::Macros,
        Self::Profiles,
    ];

    fn key(self) -> &'static str {
        match self {
            Self::Performance => "tab.performance",
            Self::Buttons => "tab.buttons",
            Self::Lighting => "tab.lighting",
            Self::Macros => "tab.macros",
            Self::Profiles => "tab.profiles",
            Self::Settings => "tab.settings",
            Self::Debug => "tab.debug",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ThemeOption(pub ThemeChoice);

impl fmt::Display for ThemeOption {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        let label = match self.0 {
            ThemeChoice::System => "System",
            ThemeChoice::Light => "Light",
            ThemeChoice::Dark => "Dark",
        };
        formatter.write_str(label)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct LangOption(pub Language);

impl fmt::Display for LangOption {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        let label = match self.0 {
            Language::System => "System",
            Language::En => "English",
            Language::Ru => "Русский",
        };
        formatter.write_str(label)
    }
}

#[derive(Debug, Clone)]
pub struct ActionOption {
    pub action: Action,
    pub label: String,
}

impl ActionOption {
    fn from_action(action: Action, macros: &[MacroDef]) -> Self {
        let label = match action {
            Action::Disabled => "Disabled".to_owned(),
            Action::Mouse(MouseButton::Left) => "Left click".to_owned(),
            Action::Mouse(MouseButton::Right) => "Right click".to_owned(),
            Action::Mouse(MouseButton::Middle) => "Middle click".to_owned(),
            Action::Mouse(MouseButton::Back) => "Back (M4)".to_owned(),
            Action::Mouse(MouseButton::Forward) => "Forward (M5)".to_owned(),
            Action::Mouse(MouseButton::Button6) => "Mouse button 6".to_owned(),
            Action::Mouse(MouseButton::Button7) => "Mouse button 7".to_owned(),
            Action::Mouse(MouseButton::Button8) => "Mouse button 8".to_owned(),
            Action::Scroll(ScrollDirection::Up) => "Scroll up".to_owned(),
            Action::Scroll(ScrollDirection::Down) => "Scroll down".to_owned(),
            Action::Scroll(ScrollDirection::Left) => "Tilt left".to_owned(),
            Action::Scroll(ScrollDirection::Right) => "Tilt right".to_owned(),
            Action::DpiUp => "Next CPI stage".to_owned(),
            Action::DpiDown => "Previous CPI stage".to_owned(),
            Action::DpiCycle => "Cycle CPI stage".to_owned(),
            Action::DpiStepUp => "CPI + step".to_owned(),
            Action::DpiStepDown => "CPI − step".to_owned(),
            Action::DpiLock { cpi } => format!("Sniper CPI ({cpi})"),
            Action::ProfileNext => "Next profile".to_owned(),
            Action::ProfilePrev => "Previous profile".to_owned(),
            Action::OnboardSlot { slot } => format!("Onboard slot {}", slot + 1),
            Action::OnboardToggle => "Toggle onboard mode".to_owned(),
            Action::OnboardNext => "Next onboard slot".to_owned(),
            Action::OnboardPrev => "Previous onboard slot".to_owned(),
            Action::ShowPower => "Show battery level".to_owned(),
            Action::Media(key) => media_label(key).to_owned(),
            Action::Key(combo) => {
                let mut parts = Vec::new();
                if combo.modifiers.ctrl {
                    parts.push("Ctrl".to_owned());
                }
                if combo.modifiers.shift {
                    parts.push("Shift".to_owned());
                }
                if combo.modifiers.alt {
                    parts.push("Alt".to_owned());
                }
                if combo.modifiers.gui {
                    parts.push("Win".to_owned());
                }
                parts.push(hid_usage_label(combo.usage));
                parts.join(" + ")
            }
            Action::Macro { id } => {
                if let Some(m) = macros.iter().find(|m| m.id == id) {
                    format!("Macro: {}", m.name)
                } else {
                    format!("Macro #{id}")
                }
            }
        };
        Self { action, label }
    }
}

impl PartialEq for ActionOption {
    fn eq(&self, other: &Self) -> bool {
        self.action == other.action
    }
}

impl Eq for ActionOption {}

impl fmt::Display for ActionOption {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str(&self.label)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct MacroTriggerOption(pub MacroTrigger);

impl fmt::Display for MacroTriggerOption {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str(self.0.label())
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct MacroTargetOption(pub MacroTarget);

impl fmt::Display for MacroTargetOption {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str(&self.0.label())
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct HidKeyOption(pub u8);

impl fmt::Display for HidKeyOption {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str(&hid_usage_label(self.0))
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct MediaOption(pub MediaKey);

impl fmt::Display for MediaOption {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str(media_label(self.0))
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ButtonTargetOption(pub usize);

impl fmt::Display for ButtonTargetOption {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(formatter, "M{}", self.0 + 1)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct OnboardSlotOption {
    slot: u8,
    active: bool,
}

impl fmt::Display for OnboardSlotOption {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        if self.active {
            write!(formatter, "Slot {} ◀", self.slot + 1)
        } else {
            write!(formatter, "Slot {}", self.slot + 1)
        }
    }
}

const fn media_label(key: MediaKey) -> &'static str {
    match key {
        MediaKey::Mute => "Media: Mute",
        MediaKey::VolumeUp => "Media: Volume +",
        MediaKey::VolumeDown => "Media: Volume −",
        MediaKey::PlayPause => "Media: Play / Pause",
        MediaKey::Stop => "Media: Stop",
        MediaKey::Previous => "Media: Previous track",
        MediaKey::Next => "Media: Next track",
        MediaKey::Email => "Media: Mail",
        MediaKey::Calculator => "Media: Calculator",
        MediaKey::MyComputer => "Media: My Computer",
        MediaKey::WebSearch => "Media: Web Search",
        MediaKey::Home => "Media: Browser Home",
        MediaKey::WebRefresh => "Media: Browser Refresh",
        MediaKey::WebStop => "Media: Browser Stop",
        MediaKey::WebForward => "Media: Browser Forward",
        MediaKey::WebBack => "Media: Browser Back",
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DeviceOption {
    index: usize,
    label: String,
}

impl fmt::Display for DeviceOption {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str(&self.label)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct TriggerOption(pub TriggerMode);

impl fmt::Display for TriggerOption {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        let label = match self.0 {
            TriggerMode::WhileProcessRunning => "While running",
            TriggerMode::FocusBased => "On focus",
        };
        formatter.write_str(label)
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ProfileOption {
    id: Option<String>,
    label: String,
}

impl fmt::Display for ProfileOption {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str(&self.label)
    }
}

/// UI messages.
#[derive(Debug, Clone)]
pub enum Message {
    // Window chrome (Discord-style frameless)
    TitlePress,
    MinimizeWindow,
    MaximizeWindow,
    CloseWindow,
    BringToFront,
    WindowEvent((window::Id, window::Event)),
    ResizeWindow(window::Direction),
    // Navigation & Sync
    Tab(Tab),
    Device(usize),
    Refresh,
    Tick,
    PollState,
    PollDebug,
    // DPI & Performance
    SelectDpiStage(usize),
    CycleStageColor(usize),
    DpiX(u16),
    DpiY(u16),
    DpiXInput(String),
    DpiYInput(String),
    StepDpiX(i32),
    StepDpiY(i32),
    ToggleLinkXy(bool),
    Polling(u16),
    Lod(Lod),
    PowerMode(PowerMode),
    MotionSync(bool),
    Ripple(bool),
    AngleSnap(bool),
    Glass(bool),
    AngleTuning(u8),
    SleepMinutes(u8),
    KeyDelay(u8),
    // Lighting
    Brightness(u8),
    LightPreset(u8),
    LightColorBits(u8),
    LightAutoOff(bool),
    ColorHex(String),
    // Profiles & Monitored Applications
    ProfileName(String),
    ApplyProfile(String),
    UpdateProfile(String),
    DeleteProfile(String),
    SaveProfile,
    CreateDefaultProfile,
    SelectOnboardSlot(OnboardSlotOption),
    SaveOnboard,
    Restore,
    Reboot,
    // Buttons
    SelectEditButton(ButtonTargetOption),
    SetButtonAction(usize, ActionOption),
    ToggleComboMod(u8),
    SelectComboKey(HidKeyOption),
    ApplyComboShortcut,
    ApplyMediaKey(MediaOption),
    ResetButtonsDefault,
    // Macros
    SelectMacro(u32),
    NewMacro,
    DeleteMacro(u32),
    MacroName(String),
    MacroTriggerSelect(MacroTriggerOption),
    ToggleMacroRecord,
    MacroKeyEvent(Event),
    AddMacroStep,
    AddMacroDelay,
    RemoveMacroStep(usize),
    SetMacroStepTarget(usize, MacroTargetOption),
    SetMacroStepDelay(usize, String),
    SaveMacro,
    DefaultProfile(ProfileOption),
    AutoProfiles(bool),
    LocateAppsBrowse,
    LocateAppsClose,
    AppSearch(String),
    PickDiscoveredApp(DiscoveredApp),
    BrowseExeFile,
    RuleName(String),
    RuleExe(String),
    RuleTrigger(TriggerOption),
    AddManualRule,
    SetRuleProfile(String, ProfileOption),
    SetRuleTrigger(String, TriggerOption),
    MoveRuleUp(usize),
    MoveRuleDown(usize),
    ToggleRule(String),
    DeleteRule(String),
    // Settings & Debug
    Theme(ThemeOption),
    AccentPreset(Rgb),
    Language(LangOption),
    Autostart(bool),
    StartMinimized(bool),
    Notifications(bool),
    Pause(bool),
    ShowDebug(bool),
    SetDebugMode(DebugMode),
    SetDebugFilter(DebugFilter),
    ToggleDebugLive,
    ClearDebug,
    CopyDebug,
    ShutdownAll,
}

/// The GUI application state.
pub struct App {
    lang: Lang,
    system_dark: bool,
    theme_choice: ThemeChoice,
    accent: Color,
    tab: Tab,
    state: DaemonState,
    profiles: Vec<Profile>,
    config: AppConfig,
    selected: usize,
    status: String,
    debug_flag: bool,
    packets: Vec<PacketLogEntry>,
    copied_notice: bool,
    mock: bool,
    title_icon: svg::Handle,
    mouse_svg_dark: svg::Handle,
    mouse_svg_light: svg::Handle,
    last_title_click: Option<Instant>,
    debug_filter: DebugFilter,
    debug_live: bool,
    log_path_display: String,
    save_feedback_until: Option<Instant>,
    startup_sync_attempts: u8,
    window_size: iced::Size,
    // Active device editable parameters
    param: MouseParam,
    active_stage: usize,
    link_xy: bool,
    dpi_x_input: String,
    dpi_y_input: String,
    sleep_time: u16,
    lighting: Lighting,
    color_hex: String,
    buttons: MouseKeyMap,
    selected_button: usize,
    combo_mods: Modifiers,
    combo_key: u8,
    button_guard_warning: bool,
    target_onboard_slot: u8,
    // Macro editor state
    selected_macro_id: Option<u32>,
    macro_draft: Option<MacroDef>,
    macro_delay_inputs: Vec<String>,
    macro_recording: bool,
    macro_record_last: Option<Instant>,
    // Debounce & flush tracking
    param_dirty: bool,
    sleep_dirty: bool,
    lighting_dirty: bool,
    debounce_deadline: Option<Instant>,
    flash_poll_until: Option<Instant>,
    // Profile & Monitored App state
    profile_name: String,
    rule_name: String,
    rule_exe: String,
    rule_trigger: TriggerMode,
    rule_profile: Option<String>,
    show_app_picker: bool,
    discovered_apps: Vec<DiscoveredApp>,
    app_search: String,
}

impl App {
    /// Creates the window state, triggers an initial non-blocking snapshot load,
    /// and brings the newly created window cleanly to the foreground.
    pub fn boot(mock: bool, debug_flag: bool) -> (Self, Task<Message>) {
        let log_path_display = AppPaths::discover()
            .map(|p| p.log_file().display().to_string())
            .unwrap_or_default();
        let mut app = Self {
            lang: Lang::system(),
            system_dark: system_prefers_dark(),
            theme_choice: ThemeChoice::System,
            accent: Color::from_rgb8(0x25, 0x63, 0xEB),
            tab: Tab::Performance,
            state: DaemonState::default(),
            profiles: Vec::new(),
            config: AppConfig::default(),
            selected: 0,
            status: String::new(),
            debug_flag,
            packets: Vec::new(),
            copied_notice: false,
            mock,
            title_icon: svg::Handle::from_memory(APP_SVG_BYTES),
            mouse_svg_dark: svg::Handle::from_memory(MOUSE_SA_MH01_SVG.as_bytes()),
            mouse_svg_light: svg::Handle::from_memory(build_light_mouse_svg().into_bytes()),
            last_title_click: None,
            debug_filter: DebugFilter::All,
            debug_live: true,
            log_path_display,
            save_feedback_until: None,
            startup_sync_attempts: 0,
            window_size: iced::Size::new(MIN_WIN_W, MIN_WIN_H),
            param: MouseParam::default(),
            active_stage: 1,
            link_xy: true,
            dpi_x_input: "800".to_owned(),
            dpi_y_input: "800".to_owned(),
            sleep_time: 300,
            lighting: Lighting::default(),
            color_hex: "#1E90FF".to_owned(),
            buttons: MouseKeyMap::default(),
            selected_button: 5,
            combo_mods: Modifiers::NONE,
            combo_key: 0x04,
            button_guard_warning: false,
            target_onboard_slot: 0,
            selected_macro_id: None,
            macro_draft: None,
            macro_delay_inputs: Vec::new(),
            macro_recording: false,
            macro_record_last: None,
            param_dirty: false,
            sleep_dirty: false,
            lighting_dirty: false,
            debounce_deadline: None,
            flash_poll_until: None,
            profile_name: String::new(),
            rule_name: String::new(),
            rule_exe: String::new(),
            rule_trigger: TriggerMode::WhileProcessRunning,
            rule_profile: None,
            show_app_picker: false,
            discovered_apps: Vec::new(),
            app_search: String::new(),
        };

        app.reload(true);
        if !app.state.running || app.state.devices.is_empty() {
            app.startup_sync_attempts = 15;
        }
        let task = Task::batch([
            window::latest().and_then(window::gain_focus),
            Task::done(Message::BringToFront),
        ]);
        (app, task)
    }

    fn t(&self, key: &str) -> &'static str {
        translate(self.lang, key)
    }

    fn tokens(&self) -> Tokens {
        Tokens::from_choice(self.theme_choice, self.system_dark, self.accent)
    }

    fn current_device(&self) -> Option<&DeviceSnapshot> {
        self.state.devices.get(self.selected)
    }

    fn current_caps(&self) -> DeviceCapability {
        self.current_device()
            .and_then(|dev| find_model_by_id(&dev.model_id))
            .map(|model| model.caps)
            .unwrap_or(SA_MH01)
    }

    fn debug_visible(&self) -> bool {
        self.debug_flag || self.config.debug_tab || self.config.debug_mode != DebugMode::Off
    }

    fn reload(&mut self, sync_controls: bool) {
        if let Ok(Response::Config(config)) = call(&Request::GetConfig) {
            self.config = *config;
            self.theme_choice = self.config.theme;
            self.lang = Lang::resolve(self.config.language);
            self.accent = Color::from_rgb8(
                self.config.accent.r,
                self.config.accent.g,
                self.config.accent.b,
            );
            if self.macro_draft.is_none()
                && let Some(first) = self.config.macros.first()
            {
                self.load_macro_draft(first.clone());
            }
        }
        match call(&Request::GetState) {
            Ok(Response::State(state)) => {
                self.state = *state;
                self.status.clear();
                if self.selected >= self.state.devices.len() {
                    self.selected = 0;
                }
                if sync_controls && self.debounce_deadline.is_none() {
                    self.sync_from_device();
                }
            }
            Ok(Response::Error { message }) => self.status = message,
            Ok(_) => {}
            Err(error) => self.status = format!("{}: {error}", self.t("error.daemon")),
        }
        match call(&Request::ListProfiles) {
            Ok(Response::Profiles { profiles }) => self.profiles = profiles,
            Ok(Response::Error { message }) => self.status = message,
            Ok(_) => {}
            Err(error) => self.status = format!("{}: {error}", self.t("error.daemon")),
        }
        if self.tab == Tab::Debug || self.debug_visible() {
            self.reload_debug_log();
        }
    }

    fn reload_debug_log(&mut self) {
        if let Ok(Response::DebugLog { packets }) = call(&Request::GetDebugLog) {
            self.packets = packets;
        }
    }

    fn poll_state(&mut self) -> Task<Message> {
        if self.debounce_deadline.is_some() {
            return Task::none();
        }
        if let Ok(Response::State(state)) = call(&Request::GetState) {
            if state.shutting_down || !state.running {
                return window::latest().and_then(window::close);
            }
            if *state != self.state {
                let active_changed = state.active_profile != self.state.active_profile;
                self.state = *state;
                if self.selected >= self.state.devices.len() {
                    self.selected = 0;
                }
                self.sync_from_device();
                if active_changed
                    && let Ok(Response::Profiles { profiles }) = call(&Request::ListProfiles)
                {
                    self.profiles = profiles;
                }
            }
        }
        Task::none()
    }

    fn sync_from_device(&mut self) {
        let Some(device) = self.state.devices.get(self.selected) else {
            return;
        };
        self.param = device.param.clone();
        self.link_xy = !self.param.split_xy && self.param.cpi_x == self.param.cpi_y;
        self.dpi_x_input = self.param.cpi_x.to_string();
        self.dpi_y_input = self.param.cpi_y.to_string();
        if let Some(idx) = self
            .param
            .dpi_levels
            .iter()
            .position(|v| *v == u32::from(self.param.cpi_x))
        {
            self.active_stage = idx;
        }
        self.sleep_time = device.sleep_time;
        self.lighting = device.lighting;
        self.color_hex = format!(
            "#{:02X}{:02X}{:02X}",
            self.lighting.color.r, self.lighting.color.g, self.lighting.color.b
        );
        self.buttons = device.buttons;
        self.target_onboard_slot = device
            .onboard_index
            .min(device.onboard_slots.saturating_sub(1));
    }

    fn device_id(&self) -> Option<String> {
        self.state
            .devices
            .get(self.selected)
            .map(|device| device.id.clone())
    }

    fn send(&mut self, request: Request) {
        match call(&request) {
            Ok(Response::Error { message }) => self.status = message,
            Ok(_) => {
                self.status.clear();
                self.flash_poll_until = Some(Instant::now() + Duration::from_millis(1400));
            }
            Err(error) => self.status = error.to_string(),
        }
        self.reload(true);
    }

    fn send_now_param(&mut self) {
        if let Some(device) = self.device_id() {
            let param = Box::new(self.param.clone());
            self.param_dirty = false;
            self.send(Request::SetMouseParam { device, param });
        }
    }

    fn send_now_lighting(&mut self) {
        if let Some(device) = self.device_id() {
            self.lighting_dirty = false;
            self.param.light_byte = self.lighting.to_light_byte();
            self.send(Request::SetLighting {
                device,
                lighting: self.lighting,
            });
        }
    }

    fn schedule_param_write(&mut self) {
        self.param_dirty = true;
        self.debounce_deadline = Some(Instant::now() + UI_DEBOUNCE);
    }

    fn schedule_sleep_write(&mut self) {
        self.sleep_dirty = true;
        self.debounce_deadline = Some(Instant::now() + UI_DEBOUNCE);
    }

    fn schedule_lighting_write(&mut self) {
        self.lighting_dirty = true;
        self.debounce_deadline = Some(Instant::now() + UI_DEBOUNCE);
    }

    fn flush_debounced(&mut self) {
        let Some(deadline) = self.debounce_deadline else {
            return;
        };
        if Instant::now() < deadline {
            return;
        }
        self.debounce_deadline = None;
        let Some(device) = self.device_id() else {
            return;
        };
        if self.param_dirty {
            self.param_dirty = false;
            let param = Box::new(self.param.clone());
            match call(&Request::SetMouseParam {
                device: device.clone(),
                param,
            }) {
                Ok(Response::Error { message }) => self.status = message,
                Ok(_) => self.flash_poll_until = Some(Instant::now() + Duration::from_millis(1400)),
                Err(error) => self.status = error.to_string(),
            }
        }
        if self.sleep_dirty {
            self.sleep_dirty = false;
            let _ = call(&Request::SetSleepTime {
                device: device.clone(),
                seconds: self.sleep_time,
            });
            self.flash_poll_until = Some(Instant::now() + Duration::from_millis(1400));
        }
        if self.lighting_dirty {
            self.lighting_dirty = false;
            let _ = call(&Request::SetLighting {
                device,
                lighting: self.lighting,
            });
            self.flash_poll_until = Some(Instant::now() + Duration::from_millis(1400));
        }
        self.reload(false);
    }

    fn set_active_dpi(&mut self, x: u16, y: u16) {
        let caps = self.current_caps();
        let cx = caps.dpi.clamp(x);
        let cy = if self.link_xy { cx } else { caps.dpi.clamp(y) };
        self.param.cpi_x = cx;
        self.param.cpi_y = cy;
        self.param.split_xy = !self.link_xy && cx != cy;
        if self.active_stage < self.param.dpi_levels.len() {
            self.param.dpi_levels[self.active_stage] = u32::from(cx);
        }
        self.dpi_x_input = cx.to_string();
        self.dpi_y_input = cy.to_string();
        self.schedule_param_write();
    }

    fn persist_config(&mut self) {
        let config = self.config.clone();
        self.send(Request::SetConfig {
            config: Box::new(config),
        });
    }

    fn subscription(&self) -> Subscription<Message> {
        let mut subs = vec![
            window::events().map(Message::WindowEvent),
            Subscription::run(state_500ms_stream),
        ];
        if self.debounce_deadline.is_some()
            || self.flash_poll_until.is_some()
            || self.save_feedback_until.is_some()
            || self.startup_sync_attempts > 0
        {
            subs.push(Subscription::run(tick_100ms_stream));
        } else if self.tab == Tab::Debug && self.debug_live {
            subs.push(Subscription::run(debug_400ms_stream));
        }
        if self.macro_recording && self.tab == Tab::Macros {
            subs.push(iced::event::listen().map(Message::MacroKeyEvent));
        }
        Subscription::batch(subs)
    }

    fn update(&mut self, message: Message) -> Task<Message> {
        match message {
            Message::TitlePress => {
                let now = Instant::now();
                let is_double = self
                    .last_title_click
                    .is_some_and(|prev| now.duration_since(prev) <= Duration::from_millis(320));
                self.last_title_click = if is_double { None } else { Some(now) };
                if is_double {
                    return window::latest().and_then(window::toggle_maximize);
                }
                return window::latest().and_then(window::drag);
            }
            Message::MinimizeWindow => {
                return window::latest().and_then(|id| window::minimize(id, true));
            }
            Message::MaximizeWindow => {
                return window::latest().and_then(window::toggle_maximize);
            }
            Message::CloseWindow => {
                return window::latest().and_then(window::close);
            }
            Message::BringToFront => {
                let _ = rawm_platform::focus_existing_window("OpenRawmHub");
                return window::latest().and_then(window::gain_focus);
            }
            Message::WindowEvent((id, event)) => match event {
                window::Event::Resized(size) => {
                    if size.width < MIN_WIN_W - 0.5 || size.height < MIN_WIN_H - 0.5 {
                        let clamped =
                            iced::Size::new(size.width.max(MIN_WIN_W), size.height.max(MIN_WIN_H));
                        self.window_size = clamped;
                        return Task::batch([
                            window::set_min_size(id, Some(iced::Size::new(MIN_WIN_W, MIN_WIN_H))),
                            window::resize(id, clamped),
                        ]);
                    }
                    self.window_size = size;
                }
                window::Event::Rescaled(_) => {
                    // Re-apply logical size + min_size after monitor DPI changes
                    // so frameless cross-monitor drags never shrink or distort UI scale.
                    let target = iced::Size::new(
                        self.window_size.width.max(MIN_WIN_W),
                        self.window_size.height.max(MIN_WIN_H),
                    );
                    return Task::batch([
                        window::set_min_size(id, Some(iced::Size::new(MIN_WIN_W, MIN_WIN_H))),
                        window::resize(id, target),
                    ]);
                }
                _ => {}
            },
            Message::ResizeWindow(dir) => {
                return window::latest().and_then(move |id| window::drag_resize(id, dir));
            }
            Message::Tab(tab) => {
                self.tab = tab;
                self.copied_notice = false;
                if tab != Tab::Macros {
                    self.macro_recording = false;
                    self.macro_record_last = None;
                }
                self.reload(true);
            }
            Message::Device(index) => {
                self.selected = index;
                self.sync_from_device();
            }
            Message::Refresh => self.reload(true),
            Message::Tick => {
                self.flush_debounced();
                if self.startup_sync_attempts > 0 {
                    self.startup_sync_attempts -= 1;
                    self.reload(true);
                    if self.state.running && !self.state.devices.is_empty() {
                        self.startup_sync_attempts = 0;
                    }
                    let _ = rawm_platform::focus_existing_window("OpenRawmHub");
                }
                let now = Instant::now();
                if let Some(until) = self.flash_poll_until
                    && now >= until
                {
                    self.flash_poll_until = None;
                    self.reload(false);
                }
                if let Some(until) = self.save_feedback_until
                    && now >= until
                {
                    self.save_feedback_until = None;
                }
            }
            Message::PollState => return self.poll_state(),
            Message::PollDebug => self.reload_debug_log(),
            Message::SelectDpiStage(idx) => {
                self.active_stage = idx;
                let stage_val = self
                    .param
                    .dpi_levels
                    .get(idx)
                    .copied()
                    .filter(|v| *v > 0)
                    .unwrap_or(u32::from(self.param.cpi_x));
                let cpi = u16::try_from(stage_val).unwrap_or(self.param.cpi_x);
                self.set_active_dpi(cpi, cpi);
            }
            Message::CycleStageColor(idx) => {
                if let Some(slot) = self.param.level_colors.get_mut(idx) {
                    *slot = (*slot % 7) + 1;
                    self.schedule_param_write();
                }
            }
            Message::DpiX(value) => self.set_active_dpi(value, self.param.cpi_y),
            Message::DpiY(value) => self.set_active_dpi(self.param.cpi_x, value),
            Message::DpiXInput(raw) => {
                self.dpi_x_input = raw.clone();
                if let Ok(parsed) = raw.trim().parse::<u16>() {
                    let caps = self.current_caps();
                    if parsed >= caps.dpi.min && parsed <= caps.dpi.max {
                        self.set_active_dpi(parsed, self.param.cpi_y);
                    }
                }
            }
            Message::DpiYInput(raw) => {
                self.dpi_y_input = raw.clone();
                if let Ok(parsed) = raw.trim().parse::<u16>() {
                    let caps = self.current_caps();
                    if parsed >= caps.dpi.min && parsed <= caps.dpi.max {
                        self.set_active_dpi(self.param.cpi_x, parsed);
                    }
                }
            }
            Message::StepDpiX(delta) => {
                let next = (i32::from(self.param.cpi_x) + delta).max(0) as u16;
                self.set_active_dpi(next, self.param.cpi_y);
            }
            Message::StepDpiY(delta) => {
                let next = (i32::from(self.param.cpi_y) + delta).max(0) as u16;
                self.set_active_dpi(self.param.cpi_x, next);
            }
            Message::ToggleLinkXy(linked) => {
                self.link_xy = linked;
                let x = self.param.cpi_x;
                let y = if linked { x } else { self.param.cpi_y };
                self.set_active_dpi(x, y);
            }
            Message::Polling(rate) => {
                self.param.polling_rate = rate;
                self.send_now_param();
            }
            Message::Lod(lod) => {
                self.param.lod = lod.as_u8();
                self.send_now_param();
            }
            Message::PowerMode(mode) => {
                self.param.power_mode = mode.as_u8();
                self.send_now_param();
            }
            Message::MotionSync(value) => {
                self.param.motion_sync = value;
                self.send_now_param();
            }
            Message::Ripple(value) => {
                self.param.ripple_control = value;
                self.send_now_param();
            }
            Message::AngleSnap(value) => {
                self.param.angle_snapping = value;
                self.send_now_param();
            }
            Message::Glass(value) => {
                self.param.glass_mode = value;
                self.send_now_param();
            }
            Message::AngleTuning(value) => {
                self.param.angle_tuning = value;
                self.schedule_param_write();
            }
            Message::SleepMinutes(minutes) => {
                self.sleep_time = u16::from(minutes) * 60;
                self.schedule_sleep_write();
            }
            Message::KeyDelay(ms) => {
                if self.param.key_delays.is_empty() {
                    self.param.key_delays = vec![ms; 8];
                } else {
                    self.param.key_delays.fill(ms);
                }
                self.schedule_param_write();
            }
            Message::Brightness(value) => {
                self.lighting.brightness = value;
                self.schedule_lighting_write();
            }
            Message::LightPreset(mode) => {
                self.lighting.mode = mode;
                self.send_now_lighting();
            }
            Message::LightColorBits(bits) => {
                let rgb = Lighting::rgb_from_bits(bits);
                self.lighting.color = rgb;
                self.color_hex = format!("#{:02X}{:02X}{:02X}", rgb.r, rgb.g, rgb.b);
                self.send_now_lighting();
            }
            Message::LightAutoOff(enabled) => {
                self.lighting.auto_off = enabled;
                self.send_now_lighting();
            }
            Message::ColorHex(value) => {
                self.color_hex = value.clone();
                if let Some(rgb) = parse_hex_rgb(&value) {
                    self.lighting.color = rgb;
                    self.schedule_lighting_write();
                }
            }
            Message::ProfileName(value) => self.profile_name = value,
            Message::ApplyProfile(id) => self.send(Request::ApplyProfile { id }),
            Message::UpdateProfile(id) => {
                if let Some(existing) = self.profiles.iter().find(|p| p.id == id).cloned() {
                    let mut updated = existing;
                    updated.mouse = Some(self.param.clone());
                    updated.buttons = Some(self.buttons);
                    updated.lighting = Some(self.lighting);
                    updated.sleep_time = Some(self.sleep_time);
                    self.send(Request::SaveProfile {
                        profile: Box::new(updated),
                    });
                }
            }
            Message::DeleteProfile(id) => self.send(Request::DeleteProfile { id }),
            Message::SaveProfile => self.save_new_profile(false),
            Message::CreateDefaultProfile => self.save_new_profile(true),
            Message::SelectOnboardSlot(opt) => {
                self.target_onboard_slot = opt.slot;
            }
            Message::SaveOnboard => {
                if let Some(device) = self.device_id() {
                    self.send(Request::SaveToOnboard {
                        device,
                        slot: Some(self.target_onboard_slot),
                    });
                }
            }
            Message::SelectEditButton(target) => {
                self.selected_button = target.0;
                self.button_guard_warning = false;
                if let Some(Action::Key(combo)) = self.buttons.buttons.get(target.0) {
                    self.combo_mods = combo.modifiers;
                    if combo.usage != 0 {
                        self.combo_key = combo.usage;
                    }
                }
            }
            Message::SetButtonAction(idx, option) => {
                self.apply_button_edit(idx, option.action);
            }
            Message::ToggleComboMod(bit) => {
                let mut next = self.combo_mods;
                match bit {
                    0 => next.ctrl = !next.ctrl,
                    1 => next.shift = !next.shift,
                    2 => next.alt = !next.alt,
                    _ => next.gui = !next.gui,
                }
                let active_count = usize::from(next.ctrl)
                    + usize::from(next.shift)
                    + usize::from(next.alt)
                    + usize::from(next.gui);
                if active_count <= 2 {
                    self.combo_mods = next;
                }
            }
            Message::SelectComboKey(key) => {
                self.combo_key = key.0;
            }
            Message::ApplyComboShortcut => {
                let idx = self.selected_button;
                let action = Action::Key(KeyCombo {
                    modifiers: self.combo_mods,
                    usage: self.combo_key,
                });
                self.apply_button_edit(idx, action);
            }
            Message::ApplyMediaKey(media) => {
                let idx = self.selected_button;
                self.apply_button_edit(idx, Action::Media(media.0));
            }
            Message::ResetButtonsDefault => {
                let defaults = MouseKeyMap::default();
                self.button_guard_warning = false;
                self.buttons = defaults;
                if let Some(device) = self.device_id() {
                    self.send(Request::SetButtons {
                        device,
                        buttons: defaults,
                    });
                }
            }
            Message::SelectMacro(id) => {
                self.macro_recording = false;
                self.macro_record_last = None;
                if let Some(found) = self.config.macros.iter().find(|m| m.id == id).cloned() {
                    self.load_macro_draft(found);
                }
            }
            Message::NewMacro => {
                self.macro_recording = false;
                self.macro_record_last = None;
                let next_id = self
                    .config
                    .macros
                    .iter()
                    .map(|m| m.id)
                    .max()
                    .unwrap_or(0)
                    .saturating_add(1);
                let draft = MacroDef {
                    id: next_id,
                    name: format!("Macro {next_id}"),
                    trigger: MacroTrigger::OnPress,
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
                self.load_macro_draft(draft);
            }
            Message::DeleteMacro(id) => {
                self.macro_recording = false;
                self.macro_record_last = None;
                self.config.macros.retain(|m| m.id != id);
                if self.selected_macro_id == Some(id) {
                    if let Some(next) = self.config.macros.first().cloned() {
                        self.load_macro_draft(next);
                    } else {
                        self.selected_macro_id = None;
                        self.macro_draft = None;
                        self.macro_delay_inputs.clear();
                    }
                }
                self.persist_config();
            }
            Message::MacroName(name) => {
                if let Some(draft) = self.macro_draft.as_mut() {
                    draft.name = name;
                }
            }
            Message::MacroTriggerSelect(opt) => {
                if let Some(draft) = self.macro_draft.as_mut() {
                    draft.trigger = opt.0;
                }
            }
            Message::ToggleMacroRecord => {
                if self.macro_draft.is_some() {
                    self.macro_recording = !self.macro_recording;
                    self.macro_record_last = None;
                }
            }
            Message::MacroKeyEvent(event) => {
                if self.macro_recording
                    && let Event::Keyboard(key_ev) = event
                {
                    let (is_down, key) = match key_ev {
                        keyboard::Event::KeyPressed {
                            key, repeat: false, ..
                        } => (true, key),
                        keyboard::Event::KeyReleased { key, .. } => (false, key),
                        _ => (false, keyboard::Key::Unidentified),
                    };
                    if let Some(usage) = iced_key_to_hid(&key)
                        && let Some(draft) = self.macro_draft.as_mut()
                    {
                        let now = Instant::now();
                        if let Some(prev) = self.macro_record_last {
                            let elapsed = now.duration_since(prev).as_millis().min(60_000) as u16;
                            if elapsed >= 5 && !draft.steps.is_empty() {
                                draft.steps.push(MacroStep::Delay { ms: elapsed });
                                self.macro_delay_inputs.push(elapsed.to_string());
                            }
                        }
                        self.macro_record_last = Some(now);
                        let step = if is_down {
                            MacroStep::Down {
                                target: MacroTarget::Key(usage),
                                delay_ms: 0,
                            }
                        } else {
                            MacroStep::Up {
                                target: MacroTarget::Key(usage),
                                delay_ms: 0,
                            }
                        };
                        draft.steps.push(step);
                        self.macro_delay_inputs.push("0".to_owned());
                    }
                }
            }
            Message::AddMacroStep => {
                if let Some(draft) = self.macro_draft.as_mut() {
                    draft.steps.push(MacroStep::Down {
                        target: MacroTarget::Mouse(MouseButton::Left),
                        delay_ms: 0,
                    });
                    self.macro_delay_inputs.push("0".to_owned());
                    draft.steps.push(MacroStep::Up {
                        target: MacroTarget::Mouse(MouseButton::Left),
                        delay_ms: 0,
                    });
                    self.macro_delay_inputs.push("0".to_owned());
                }
            }
            Message::AddMacroDelay => {
                if let Some(draft) = self.macro_draft.as_mut() {
                    draft.steps.push(MacroStep::Delay { ms: 40 });
                    self.macro_delay_inputs.push("40".to_owned());
                }
            }
            Message::RemoveMacroStep(index) => {
                if let Some(draft) = self.macro_draft.as_mut()
                    && index < draft.steps.len()
                {
                    draft.steps.remove(index);
                    if index < self.macro_delay_inputs.len() {
                        self.macro_delay_inputs.remove(index);
                    }
                }
            }
            Message::SetMacroStepTarget(index, opt) => {
                if let Some(draft) = self.macro_draft.as_mut()
                    && let Some(step) = draft.steps.get_mut(index)
                {
                    match step {
                        MacroStep::Down { target, .. } | MacroStep::Up { target, .. } => {
                            *target = opt.0;
                        }
                        MacroStep::Delay { .. } => {}
                    }
                }
            }
            Message::SetMacroStepDelay(index, val) => {
                if let Some(draft) = self.macro_draft.as_mut()
                    && let Some(step) = draft.steps.get_mut(index)
                {
                    if let Some(input) = self.macro_delay_inputs.get_mut(index) {
                        *input = val.clone();
                    }
                    if let Ok(parsed) = val.trim().parse::<u16>() {
                        let clamped = parsed.min(60_000);
                        match step {
                            MacroStep::Down { delay_ms, .. } | MacroStep::Up { delay_ms, .. } => {
                                *delay_ms = clamped
                            }
                            MacroStep::Delay { ms } => *ms = clamped,
                        }
                    }
                }
            }
            Message::SaveMacro => {
                self.macro_recording = false;
                self.macro_record_last = None;
                if let Some(mut draft) = self.macro_draft.clone() {
                    if draft.name.trim().is_empty() {
                        draft.name = format!("Macro {}", draft.id);
                    }
                    if let Some(existing) = self.config.macros.iter_mut().find(|m| m.id == draft.id)
                    {
                        *existing = draft.clone();
                    } else {
                        self.config.macros.push(draft.clone());
                    }
                    self.selected_macro_id = Some(draft.id);
                    self.macro_draft = Some(draft.clone());
                    self.persist_config();
                    if self
                        .buttons
                        .buttons
                        .iter()
                        .any(|a| matches!(a, Action::Macro { id } if *id == draft.id))
                        && let Some(device) = self.device_id()
                    {
                        self.send(Request::SetButtons {
                            device,
                            buttons: self.buttons,
                        });
                    }
                    self.save_feedback_until = Some(Instant::now() + Duration::from_secs(2));
                }
            }
            Message::Restore => {
                if let Some(device) = self.device_id() {
                    self.send(Request::Restore { device });
                }
            }
            Message::Reboot => {
                if let Some(device) = self.device_id() {
                    self.send(Request::Reboot { device });
                }
            }
            Message::DefaultProfile(option) => {
                self.config.auto_profiles_default = option.id;
                self.persist_config();
            }
            Message::AutoProfiles(value) => {
                self.config.auto_profiles_enabled = value;
                self.persist_config();
            }
            Message::LocateAppsBrowse => {
                self.discovered_apps = discover_installed_apps();
                self.app_search.clear();
                self.show_app_picker = true;
            }
            Message::LocateAppsClose => self.show_app_picker = false,
            Message::AppSearch(value) => self.app_search = value,
            Message::PickDiscoveredApp(app_entry) => {
                self.add_rule_for(app_entry.name, app_entry.process);
                self.show_app_picker = false;
            }
            Message::BrowseExeFile => {
                if let Some((name, stem, _path)) = browse_executable(self.t("label.select_exe")) {
                    self.add_rule_for(name, stem);
                }
            }
            Message::RuleName(value) => self.rule_name = value,
            Message::RuleExe(value) => self.rule_exe = value,
            Message::RuleTrigger(option) => self.rule_trigger = option.0,
            Message::AddManualRule => {
                let exe = self.rule_exe.trim().to_owned();
                if !exe.is_empty() {
                    let name = if self.rule_name.trim().is_empty() {
                        exe.clone()
                    } else {
                        self.rule_name.trim().to_owned()
                    };
                    self.add_rule_for(name, exe);
                    self.rule_name.clear();
                    self.rule_exe.clear();
                }
            }
            Message::SetRuleProfile(rule_id, option) => {
                if let Some(rule) = self.config.rules.iter_mut().find(|r| r.id == rule_id)
                    && let Some(profile_id) = option.id
                {
                    let model_id = self
                        .profiles
                        .iter()
                        .find(|p| p.id == profile_id)
                        .map(|p| p.model_id.clone())
                        .unwrap_or_default();
                    rule.profiles = vec![RuleProfile {
                        model_id,
                        profile_id,
                    }];
                    self.persist_config();
                }
            }
            Message::SetRuleTrigger(rule_id, option) => {
                if let Some(rule) = self.config.rules.iter_mut().find(|r| r.id == rule_id) {
                    rule.trigger = option.0;
                    self.persist_config();
                }
            }
            Message::MoveRuleUp(idx) => {
                if idx > 0 && idx < self.config.rules.len() {
                    self.config.rules.swap(idx - 1, idx);
                    self.persist_config();
                }
            }
            Message::MoveRuleDown(idx) => {
                if idx + 1 < self.config.rules.len() {
                    self.config.rules.swap(idx, idx + 1);
                    self.persist_config();
                }
            }
            Message::ToggleRule(id) => {
                if let Some(rule) = self.config.rules.iter_mut().find(|r| r.id == id) {
                    rule.enabled = !rule.enabled;
                    self.persist_config();
                }
            }
            Message::DeleteRule(id) => {
                self.config.rules.retain(|r| r.id != id);
                self.persist_config();
            }
            Message::Theme(option) => {
                self.theme_choice = option.0;
                self.config.theme = option.0;
                self.persist_config();
            }
            Message::AccentPreset(rgb) => {
                self.config.accent = rgb;
                self.accent = Color::from_rgb8(rgb.r, rgb.g, rgb.b);
                self.persist_config();
            }
            Message::Language(option) => {
                self.config.language = option.0;
                self.lang = Lang::resolve(option.0);
                self.persist_config();
            }
            Message::Autostart(value) => {
                self.config.launch_at_startup = value;
                if let Err(error) = rawm_platform::autostart::set_enabled(value) {
                    self.status = error.to_string();
                }
                self.persist_config();
            }
            Message::StartMinimized(value) => {
                self.config.start_minimized = value;
                self.persist_config();
            }
            Message::Notifications(value) => {
                self.config.notifications = value;
                self.persist_config();
            }
            Message::Pause(value) => {
                self.config.auto_profiles_paused = value;
                self.persist_config();
            }
            Message::ShowDebug(value) => {
                self.config.debug_tab = value;
                if value && self.config.debug_mode == DebugMode::Off {
                    self.config.debug_mode = DebugMode::Standard;
                } else if !value && !self.debug_flag {
                    self.config.debug_mode = DebugMode::Off;
                    if self.tab == Tab::Debug {
                        self.tab = Tab::Performance;
                    }
                }
                self.persist_config();
            }
            Message::SetDebugMode(mode) => {
                self.config.debug_mode = mode;
                self.config.debug_tab = mode != DebugMode::Off;
                if mode == DebugMode::Off && !self.debug_flag && self.tab == Tab::Debug {
                    self.tab = Tab::Performance;
                }
                self.persist_config();
            }
            Message::SetDebugFilter(filter) => {
                self.debug_filter = filter;
            }
            Message::ToggleDebugLive => {
                self.debug_live = !self.debug_live;
                if self.debug_live {
                    self.reload_debug_log();
                }
            }
            Message::ClearDebug => {
                let _ = call(&Request::ClearDebugLog);
                self.packets.clear();
                self.copied_notice = false;
            }
            Message::CopyDebug => {
                let text_dump = self
                    .packets
                    .iter()
                    .filter(|p| self.debug_filter.matches(p.direction))
                    .map(|p| {
                        let dir = match p.direction {
                            PacketDirection::Tx => "TX",
                            PacketDirection::Rx => "RX",
                            PacketDirection::Ipc => "IPC",
                            PacketDirection::Watcher => "WATCH",
                            PacketDirection::Profile => "PROF",
                            PacketDirection::System => "SYS",
                        };
                        format!(
                            "[{}] {} {} | {} | {}",
                            p.unix_ms, dir, p.device, p.summary, p.hex
                        )
                    })
                    .collect::<Vec<_>>()
                    .join("\n");
                self.copied_notice = true;
                return clipboard::write(text_dump);
            }
            Message::ShutdownAll => {
                let _ = call(&Request::Shutdown);
                return window::latest().and_then(window::close);
            }
        }
        Task::none()
    }

    fn load_macro_draft(&mut self, draft: MacroDef) {
        self.selected_macro_id = Some(draft.id);
        self.macro_delay_inputs = draft
            .steps
            .iter()
            .map(|step| match step {
                MacroStep::Down { delay_ms, .. } | MacroStep::Up { delay_ms, .. } => {
                    delay_ms.to_string()
                }
                MacroStep::Delay { ms } => ms.to_string(),
            })
            .collect();
        self.macro_draft = Some(draft);
    }

    fn save_new_profile(&mut self, default_for_device: bool) {
        let Some(device) = self.current_device() else {
            return;
        };
        let short_model = short_model_name(&device.model_name);
        let (id, name) = if default_for_device {
            (
                rawm_profiles::model::slugify(&format!("{}-default", device.model_id)),
                format!("Default ({short_model})"),
            )
        } else {
            let trimmed = self.profile_name.trim();
            let name = if trimmed.is_empty() {
                format!("{short_model} Profile")
            } else {
                trimmed.to_owned()
            };
            (rawm_profiles::model::slugify(&name), name)
        };
        let mut profile = Profile::new(id, name, device.model_id.clone());
        profile.mouse = Some(self.param.clone());
        profile.buttons = Some(self.buttons);
        profile.lighting = Some(self.lighting);
        profile.sleep_time = Some(self.sleep_time);
        self.send(Request::SaveProfile {
            profile: Box::new(profile),
        });
        if !default_for_device {
            self.profile_name.clear();
        }
        self.save_feedback_until = Some(Instant::now() + Duration::from_secs(2));
    }

    fn add_rule_for(&mut self, name: String, exe: String) {
        let profile_id = self
            .rule_profile
            .clone()
            .or_else(|| self.state.active_profile.clone())
            .or_else(|| self.profiles.first().map(|p| p.id.clone()));
        let binding = profile_id.map(|profile_id| {
            let model_id = self
                .profiles
                .iter()
                .find(|p| p.id == profile_id)
                .map(|p| p.model_id.clone())
                .or_else(|| self.current_device().map(|d| d.model_id.clone()))
                .unwrap_or_default();
            RuleProfile {
                model_id,
                profile_id,
            }
        });
        self.config
            .rules
            .push(Rule::new(name, exe, self.rule_trigger, binding));
        self.persist_config();
    }

    fn theme(&self) -> Theme {
        let tokens = self.tokens();
        Theme::custom(
            "OpenRawmHub".to_owned(),
            theme::Palette {
                background: tokens.window_bg,
                text: tokens.text,
                primary: tokens.accent,
                warning: tokens.warning,
                success: tokens.success,
                danger: tokens.danger,
            },
        )
    }

    fn sidebar(&self, tokens: Tokens) -> Element<'_, Message> {
        let device = self.current_device();
        let short_name = device
            .map(|d| short_model_name(&d.model_name))
            .unwrap_or_else(|| self.t("device.none").to_owned());
        let conn_badge = if self.mock {
            self.t("status.mock")
        } else {
            match device.map(|d| d.transport) {
                Some(Transport::Wireless24G) => "2.4G",
                Some(Transport::Wired) => "USB",
                None => "—",
            }
        };
        let battery = device
            .and_then(|d| d.battery_percent)
            .map(|pct| {
                if device.is_some_and(|d| d.charging) {
                    format!("{pct}%+")
                } else {
                    format!("{pct}%")
                }
            })
            .unwrap_or_else(|| "—".to_owned());
        let fw = device
            .and_then(|d| d.firmware.as_deref())
            .map(|v| format!("FW {v}"))
            .unwrap_or_else(|| "FW —".to_owned());

        let refresh_btn = with_tooltip(
            tokens,
            button(text("↻").size(13).color(tokens.text_muted))
                .on_press(Message::Refresh)
                .padding(Padding::from([2, 7]))
                .style(move |_, status| button::Style {
                    background: if matches!(status, button::Status::Hovered) {
                        Some(Background::Color(tokens.control_bg))
                    } else {
                        None
                    },
                    text_color: tokens.text_muted,
                    border: Border {
                        color: if matches!(status, button::Status::Hovered) {
                            tokens.border
                        } else {
                            Color::TRANSPARENT
                        },
                        width: 1.0,
                        radius: border::Radius::from(6.0),
                    },
                    ..button::Style::default()
                }),
            self.t("tip.refresh"),
        );

        let mut dev_col = column![
            row![
                text(short_name).size(13).color(tokens.text),
                hspace(),
                refresh_btn,
            ]
            .align_y(Alignment::Center),
            row![
                pill_badge(
                    conn_badge,
                    if device.is_some() {
                        tokens.accent_soft
                    } else {
                        tokens.control_bg
                    },
                    if device.is_some() {
                        tokens.accent
                    } else {
                        tokens.text_muted
                    },
                    true,
                ),
                text(battery)
                    .size(11)
                    .font(Font::MONOSPACE)
                    .color(tokens.text),
                hspace(),
                text(fw)
                    .size(10)
                    .font(Font::MONOSPACE)
                    .color(tokens.text_muted),
            ]
            .spacing(6)
            .align_y(Alignment::Center),
        ]
        .spacing(8);

        if self.state.devices.len() > 1 {
            let options: Vec<DeviceOption> = self
                .state
                .devices
                .iter()
                .enumerate()
                .map(|(index, d)| DeviceOption {
                    index,
                    label: short_model_name(&d.model_name),
                })
                .collect();
            let selected = options.get(self.selected).cloned();
            dev_col = dev_col.push(
                dropdown(tokens, options, selected, |opt: DeviceOption| {
                    Message::Device(opt.index)
                })
                .width(Length::Fill)
                .text_size(11.0),
            );
        }

        let device_card = container(dev_col)
            .padding(10)
            .width(Length::Fill)
            .style(move |_| container::Style {
                background: Some(Background::Color(tokens.card_bg)),
                border: Border {
                    color: tokens.border,
                    width: 1.0,
                    radius: border::Radius::from(9.0),
                },
                ..container::Style::default()
            });

        let mut nav = column![].spacing(3);
        for tab in Tab::PRIMARY {
            nav = nav.push(sidebar_nav_button(
                tokens,
                self.t(tab.key()),
                self.tab == tab,
                Message::Tab(tab),
            ));
        }

        let profile_label = self
            .state
            .active_profile_name
            .clone()
            .unwrap_or_else(|| self.t("label.none").to_owned());
        let is_auto = self.state.active_rule.is_some();

        let mut profile_row = row![text(profile_label).size(11).color(tokens.text), hspace(),]
            .align_y(Alignment::Center);
        if is_auto {
            profile_row = profile_row.push(pill_badge(
                self.t("label.auto"),
                tokens.accent,
                tokens.accent_text,
                true,
            ));
        }
        let active_profile_box = container(
            column![
                text(self.t("label.active_profile"))
                    .size(10)
                    .color(tokens.text_muted),
                profile_row,
            ]
            .spacing(3),
        )
        .padding(Padding::from([7, 9]))
        .width(Length::Fill)
        .style(move |_| container::Style {
            background: Some(Background::Color(tokens.card_bg)),
            border: Border {
                color: if is_auto {
                    tokens.accent
                } else {
                    tokens.border
                },
                width: 1.0,
                radius: border::Radius::from(8.0),
            },
            ..container::Style::default()
        });

        let mut bottom_nav = column![
            active_profile_box,
            sidebar_nav_button(
                tokens,
                self.t(Tab::Settings.key()),
                self.tab == Tab::Settings,
                Message::Tab(Tab::Settings),
            ),
        ]
        .spacing(4);

        if self.debug_visible() {
            bottom_nav = bottom_nav.push(sidebar_nav_button(
                tokens,
                self.t(Tab::Debug.key()),
                self.tab == Tab::Debug,
                Message::Tab(Tab::Debug),
            ));
        }

        let sidebar_body = column![device_card, nav, vspace(), bottom_nav]
            .spacing(12)
            .padding(12)
            .width(Length::Fill)
            .height(Length::Fill);

        row![
            container(sidebar_body)
                .width(Length::Fixed(190.0))
                .height(Length::Fill)
                .style(move |_| container::Style {
                    background: Some(Background::Color(tokens.sidebar_bg)),
                    ..container::Style::default()
                }),
            container(text(""))
                .width(Length::Fixed(1.0))
                .height(Length::Fill)
                .style(move |_| container::Style {
                    background: Some(Background::Color(tokens.border)),
                    ..container::Style::default()
                }),
        ]
        .height(Length::Fill)
        .into()
    }

    fn performance(&self, tokens: Tokens) -> Element<'_, Message> {
        let caps = self.current_caps();
        let syncing =
            self.debounce_deadline.is_some() || self.current_device().is_some_and(|d| d.syncing);

        let sync_pill = if syncing {
            pill_badge(
                self.t("status.syncing"),
                Color {
                    a: 0.18,
                    ..tokens.warning
                },
                tokens.warning,
                false,
            )
        } else {
            pill_badge(
                self.t("status.saved"),
                Color {
                    a: 0.15,
                    ..tokens.success
                },
                tokens.success,
                false,
            )
        };

        let dpi_header = row![
            text(self.t("label.dpi")).size(12).color(tokens.text_muted),
            hspace(),
            sync_pill,
        ]
        .align_y(Alignment::Center)
        .into();

        // Horizontal strip of clickable DPI stage pills (stage #, value, colour dot).
        let stage_count = usize::from(caps.dpi.stages.max(4)).min(self.param.dpi_levels.len());
        let active_count = self.param.dpi_levels[..stage_count]
            .iter()
            .enumerate()
            .filter(|(i, val)| *i < 4 || **val > 0)
            .count()
            .max(1);

        let mut stages_row = row![].spacing(6).width(Length::Fill);
        for idx in 0..active_count {
            let val = self.param.dpi_levels[idx];
            let selected = idx == self.active_stage;
            let color_idx = self
                .param
                .level_colors
                .get(idx)
                .copied()
                .unwrap_or((idx as u8 % 7) + 1);
            let dot_color = stage_color(color_idx);

            let dot = button(
                container(text(""))
                    .width(Length::Fixed(8.0))
                    .height(Length::Fixed(8.0))
                    .style(move |_| container::Style {
                        background: Some(Background::Color(dot_color)),
                        border: Border {
                            radius: border::Radius::from(4.0),
                            ..Border::default()
                        },
                        ..container::Style::default()
                    }),
            )
            .on_press(Message::CycleStageColor(idx))
            .padding(2)
            .style(|_, _| button::Style {
                background: None,
                ..button::Style::default()
            });

            let label_row = row![
                dot,
                text(format!("#{}", idx + 1))
                    .size(10)
                    .font(Font::MONOSPACE)
                    .color(if selected {
                        tokens.accent_text
                    } else {
                        tokens.text_muted
                    }),
                text(format!("{val}"))
                    .size(12)
                    .font(Font::MONOSPACE)
                    .color(if selected {
                        tokens.accent_text
                    } else {
                        tokens.text
                    }),
            ]
            .spacing(5)
            .align_y(Alignment::Center);

            let stage_btn = button(container(label_row).center_x(Length::Fill))
                .on_press(Message::SelectDpiStage(idx))
                .width(Length::Fill)
                .padding(Padding::from([5, 6]))
                .style(move |_, status| {
                    let bg = if selected {
                        tokens.accent
                    } else if matches!(status, button::Status::Hovered) {
                        tokens.control_hover
                    } else {
                        tokens.control_bg
                    };
                    button::Style {
                        background: Some(Background::Color(bg)),
                        border: Border {
                            color: if selected {
                                tokens.accent
                            } else {
                                tokens.border
                            },
                            width: 1.0,
                            radius: border::Radius::from(7.0),
                        },
                        ..button::Style::default()
                    }
                });
            stages_row = stages_row.push(with_tooltip(tokens, stage_btn, self.t("tip.dpi_stage")));
        }

        let step = caps.dpi.step.max(50);
        let step_i32 = i32::from(step);
        let min_dpi = caps.dpi.min.max(50);
        let max_dpi = caps.dpi.max.max(min_dpi);

        let link_btn = with_tooltip(
            tokens,
            button(
                container(
                    text(self.t("label.link_xy"))
                        .size(11)
                        .color(if self.link_xy {
                            tokens.accent_text
                        } else {
                            tokens.text
                        }),
                )
                .center_x(Length::Fill),
            )
            .width(Length::Fixed(72.0))
            .on_press(Message::ToggleLinkXy(!self.link_xy))
            .padding(Padding::from([5, 6]))
            .style(move |_, status| {
                let bg = if self.link_xy {
                    tokens.accent
                } else if matches!(status, button::Status::Hovered) {
                    tokens.control_hover
                } else {
                    tokens.control_bg
                };
                button::Style {
                    background: Some(Background::Color(bg)),
                    border: Border {
                        color: if self.link_xy {
                            tokens.accent
                        } else {
                            tokens.border
                        },
                        width: 1.0,
                        radius: border::Radius::from(7.0),
                    },
                    ..button::Style::default()
                }
            }),
            self.t("tip.link_xy"),
        );

        let x_label = if self.link_xy {
            self.t("label.dpi")
        } else {
            self.t("label.dpi_x")
        };

        let x_editor = row![
            text(x_label)
                .size(11)
                .color(tokens.text_muted)
                .width(Length::Fixed(56.0)),
            neutral_button(tokens, "−", 13, [4, 9], Some(Message::StepDpiX(-step_i32))),
            themed_slider(tokens, min_dpi..=max_dpi, self.param.cpi_x, Message::DpiX)
                .step(step)
                .width(Length::Fill),
            neutral_button(tokens, "+", 13, [4, 9], Some(Message::StepDpiX(step_i32))),
            text_input("800", &self.dpi_x_input)
                .on_input(Message::DpiXInput)
                .font(Font::MONOSPACE)
                .size(12)
                .width(Length::Fixed(64.0))
                .padding(Padding::from([5, 7])),
            link_btn,
        ]
        .spacing(6)
        .align_y(Alignment::Center);

        let mut dpi_body = column![stages_row, x_editor].spacing(8);
        if !self.link_xy {
            let y_editor = row![
                text(self.t("label.dpi_y"))
                    .size(11)
                    .color(tokens.text_muted)
                    .width(Length::Fixed(56.0)),
                neutral_button(tokens, "−", 13, [4, 9], Some(Message::StepDpiY(-step_i32))),
                themed_slider(tokens, min_dpi..=max_dpi, self.param.cpi_y, Message::DpiY)
                    .step(step)
                    .width(Length::Fill),
                neutral_button(tokens, "+", 13, [4, 9], Some(Message::StepDpiY(step_i32))),
                text_input("800", &self.dpi_y_input)
                    .on_input(Message::DpiYInput)
                    .font(Font::MONOSPACE)
                    .size(12)
                    .width(Length::Fixed(64.0))
                    .padding(Padding::from([5, 7])),
                iced::widget::Space::new().width(Length::Fixed(72.0)),
            ]
            .spacing(6)
            .align_y(Alignment::Center);
            dpi_body = dpi_body.push(y_editor);
        }

        let dpi_card = style::card_with(tokens, 11, dpi_header, dpi_body);

        // Left column: Polling Rate, Lift-off Distance, Power Mode segmented buttons.
        let mut polling_row = row![].spacing(5).width(Length::Fill);
        let rates: &[u16] = if caps.polling_rates.is_empty() {
            &[125, 250, 500, 1000]
        } else {
            caps.polling_rates
        };
        for &rate in rates {
            let label = if rate >= 2000 && rate % 1000 == 0 {
                format!("{}K", rate / 1000)
            } else {
                format!("{rate}")
            };
            polling_row = polling_row.push(segmented_button(
                tokens,
                label,
                self.param.polling_rate == rate,
                true,
                Message::Polling(rate),
            ));
        }
        let polling_card = with_tooltip(
            tokens,
            compact_card(tokens, self.t("label.polling"), polling_row),
            self.t("tip.polling"),
        );

        let lods: &[Lod] = if caps.lods.is_empty() {
            &[Lod::Low, Lod::High]
        } else {
            caps.lods
        };
        let mut lod_row = row![].spacing(5).width(Length::Fill);
        for &lod in lods {
            let key = match lod {
                Lod::Low => "lod.low",
                Lod::Medium => "lod.medium",
                Lod::High => "lod.high",
            };
            lod_row = lod_row.push(segmented_button(
                tokens,
                self.t(key),
                self.param.lod == lod.as_u8(),
                false,
                Message::Lod(lod),
            ));
        }
        let lod_card = with_tooltip(
            tokens,
            compact_card(tokens, self.t("label.lod"), lod_row),
            self.t("tip.lod"),
        );

        let power_modes: &[PowerMode] = if caps.power_modes.is_empty() {
            &PowerMode::ALL
        } else {
            caps.power_modes
        };
        let mut power_row = row![].spacing(5).width(Length::Fill);
        for &mode in power_modes {
            let (key, tip_key) = match mode {
                PowerMode::Office => ("power.office", "tip.power_office"),
                PowerMode::Lp => ("power.lp", "tip.power_lp"),
                PowerMode::Hp => ("power.hp", "tip.power_hp"),
                PowerMode::GamingPlus => ("power.gaming_plus", "tip.power_gaming_plus"),
            };
            power_row = power_row.push(with_tooltip(
                tokens,
                segmented_button(
                    tokens,
                    self.t(key),
                    self.param.power_mode == mode.as_u8(),
                    false,
                    Message::PowerMode(mode),
                ),
                self.t(tip_key),
            ));
        }
        let power_card = compact_card(tokens, self.t("label.power_mode"), power_row);

        let left_col = column![polling_card, lod_card, power_card]
            .spacing(10)
            .width(Length::FillPortion(1));

        // Right column: Sensor card (4 toggle rows + 1px dividers) & Tuning/Timings card.
        let sensor_card = compact_card(
            tokens,
            self.t("label.sensor"),
            column![
                with_tooltip(
                    tokens,
                    toggle_row(
                        tokens,
                        self.t("label.motion_sync"),
                        self.param.motion_sync,
                        Message::MotionSync(!self.param.motion_sync),
                    ),
                    self.t("tip.motion_sync"),
                ),
                divider(tokens),
                with_tooltip(
                    tokens,
                    toggle_row(
                        tokens,
                        self.t("label.ripple"),
                        self.param.ripple_control,
                        Message::Ripple(!self.param.ripple_control),
                    ),
                    self.t("tip.ripple"),
                ),
                divider(tokens),
                with_tooltip(
                    tokens,
                    toggle_row(
                        tokens,
                        self.t("label.angle_snap"),
                        self.param.angle_snapping,
                        Message::AngleSnap(!self.param.angle_snapping),
                    ),
                    self.t("tip.angle_snap"),
                ),
                divider(tokens),
                with_tooltip(
                    tokens,
                    toggle_row(
                        tokens,
                        self.t("label.glass"),
                        self.param.glass_mode,
                        Message::Glass(!self.param.glass_mode),
                    ),
                    self.t("tip.glass"),
                ),
            ]
            .spacing(4),
        );

        let sleep_mins = u8::try_from((self.sleep_time / 60).min(15)).unwrap_or(5);
        let sleep_text = if sleep_mins == 0 {
            self.t("label.off").to_owned()
        } else {
            format!("{sleep_mins} {}", self.t("label.min_unit"))
        };
        let key_delay = self.param.key_delays.first().copied().unwrap_or(4);
        let angle_val = self.param.angle_tuning.min(30);

        let tuning_card = compact_card(
            tokens,
            self.t("label.tuning"),
            column![
                with_tooltip(
                    tokens,
                    labeled_slider(
                        tokens,
                        self.t("label.angle_tuning"),
                        format!("{angle_val}°"),
                        0..=30u8,
                        angle_val,
                        Message::AngleTuning,
                    ),
                    self.t("tip.angle_tuning"),
                ),
                with_tooltip(
                    tokens,
                    labeled_slider(
                        tokens,
                        self.t("label.sleep"),
                        sleep_text,
                        0..=15u8,
                        sleep_mins,
                        Message::SleepMinutes,
                    ),
                    self.t("tip.sleep"),
                ),
                with_tooltip(
                    tokens,
                    labeled_slider(
                        tokens,
                        self.t("label.key_delay"),
                        format!("{key_delay} {}", self.t("label.ms_unit")),
                        0..=20u8,
                        key_delay,
                        Message::KeyDelay,
                    ),
                    self.t("tip.key_delay"),
                ),
            ]
            .spacing(7),
        );

        let right_col = column![sensor_card, tuning_card]
            .spacing(10)
            .width(Length::Fixed(315.0));

        column![dpi_card, row![left_col, right_col].spacing(10)]
            .spacing(10)
            .width(Length::Fill)
            .into()
    }

    fn apply_button_edit(&mut self, index: usize, action: Action) {
        let count = usize::from(self.current_caps().buttons.max(7)).min(self.buttons.buttons.len());
        if index >= count {
            return;
        }
        let mut next = self.buttons;
        next.buttons[index] = action;
        if !next.has_left_click(count) {
            self.button_guard_warning = true;
            self.status = self.t("label.buttons_guard").to_owned();
            return;
        }
        self.button_guard_warning = false;
        self.buttons = next;
        if let Some(device) = self.device_id() {
            self.send(Request::SetButtons {
                device,
                buttons: next,
            });
        }
    }

    fn buttons_tab(&self, tokens: Tokens) -> Element<'_, Message> {
        let caps = self.current_caps();
        let count = usize::from(caps.buttons.max(7)).min(self.buttons.buttons.len());
        let selected_idx = self.selected_button.min(count.saturating_sub(1));
        let left_count = self.buttons.buttons[..count]
            .iter()
            .filter(|a| matches!(a, Action::Mouse(MouseButton::Left)))
            .count();

        let mut base_presets = vec![
            Action::Disabled,
            Action::Mouse(MouseButton::Left),
            Action::Mouse(MouseButton::Right),
            Action::Mouse(MouseButton::Middle),
            Action::Mouse(MouseButton::Back),
            Action::Mouse(MouseButton::Forward),
            Action::Scroll(ScrollDirection::Up),
            Action::Scroll(ScrollDirection::Down),
            Action::Scroll(ScrollDirection::Left),
            Action::Scroll(ScrollDirection::Right),
            Action::DpiCycle,
            Action::DpiUp,
            Action::DpiDown,
            Action::DpiStepUp,
            Action::DpiStepDown,
            Action::DpiLock { cpi: 400 },
            Action::DpiLock { cpi: 800 },
            Action::OnboardNext,
            Action::OnboardPrev,
            Action::OnboardToggle,
            Action::ShowPower,
            Action::Media(MediaKey::Mute),
            Action::Media(MediaKey::VolumeUp),
            Action::Media(MediaKey::VolumeDown),
            Action::Media(MediaKey::PlayPause),
        ];
        for m in &self.config.macros {
            base_presets.push(Action::Macro { id: m.id });
        }

        let mut list = column![].spacing(4);
        for (index, action) in self.buttons.buttons[..count].iter().enumerate() {
            if index > 0 {
                list = list.push(divider(tokens));
            }
            let is_sole_left =
                matches!(action, Action::Mouse(MouseButton::Left)) && left_count <= 1;

            let mut options: Vec<ActionOption> = Vec::with_capacity(base_presets.len() + 1);
            if !base_presets.contains(action) {
                options.push(ActionOption::from_action(*action, &self.config.macros));
            }
            for &preset in &base_presets {
                options.push(ActionOption::from_action(preset, &self.config.macros));
            }
            let selected_opt = Some(ActionOption::from_action(*action, &self.config.macros));

            let picker = dropdown(tokens, options, selected_opt, move |opt| {
                Message::SetButtonAction(index, opt)
            })
            .text_size(12.0)
            .width(Length::Fill);

            let is_selected = selected_idx == index;
            let select_btn = button(
                text(format!("M{}", index + 1))
                    .size(11)
                    .font(Font::MONOSPACE)
                    .color(if is_selected {
                        tokens.accent_text
                    } else {
                        tokens.text
                    }),
            )
            .on_press(Message::SelectEditButton(ButtonTargetOption(index)))
            .padding(Padding::from([4, 8]))
            .style(move |_, status| {
                let bg = if is_selected {
                    tokens.accent
                } else if matches!(status, button::Status::Hovered) {
                    tokens.control_hover
                } else {
                    tokens.control_bg
                };
                button::Style {
                    background: Some(Background::Color(bg)),
                    border: Border {
                        color: if is_selected {
                            tokens.accent
                        } else {
                            tokens.border
                        },
                        width: 1.0,
                        radius: border::Radius::from(6.0),
                    },
                    ..button::Style::default()
                }
            });

            let mut row_content = row![select_btn].spacing(6).align_y(Alignment::Center);
            if is_sole_left {
                row_content = row_content.push(pill_badge(
                    self.t("buttons.primary"),
                    tokens.accent_soft,
                    tokens.accent,
                    true,
                ));
            }
            row_content = row_content.push(picker);
            list = list.push(row_content.padding(Padding::from([2, 0])));
        }

        let mut list_body = column![list].spacing(6);
        if self.button_guard_warning {
            list_body = list_body.push(
                container(
                    text(self.t("label.buttons_guard"))
                        .size(11)
                        .color(tokens.warning),
                )
                .padding(Padding::from([6, 10]))
                .width(Length::Fill)
                .style(move |_| container::Style {
                    background: Some(Background::Color(Color::from_rgba(
                        tokens.warning.r,
                        tokens.warning.g,
                        tokens.warning.b,
                        0.12,
                    ))),
                    border: Border {
                        color: tokens.warning,
                        width: 1.0,
                        radius: border::Radius::from(6.0),
                    },
                    ..container::Style::default()
                }),
            );
        }

        let has_map = caps.silhouette != MouseSilhouette::None && !caps.button_hotspots.is_empty();
        if !has_map {
            list_body = list_body.push(
                row![
                    text(self.t("label.buttons_live_hint"))
                        .size(11)
                        .color(tokens.text_muted),
                    hspace(),
                    neutral_button(
                        tokens,
                        self.t("label.buttons_reset"),
                        11,
                        [5, 10],
                        Some(Message::ResetButtonsDefault),
                    ),
                ]
                .spacing(8)
                .align_y(Alignment::Center),
            );
        }

        let key_options: Vec<HidKeyOption> =
            COMMON_HID_KEYS.iter().copied().map(HidKeyOption).collect();
        let media_options: Vec<MediaOption> =
            MediaKey::ALL.iter().copied().map(MediaOption).collect();

        let mod_buttons = row![
            compact_toggle_button(
                tokens,
                "Ctrl",
                self.combo_mods.ctrl,
                Message::ToggleComboMod(0)
            ),
            compact_toggle_button(
                tokens,
                "Shift",
                self.combo_mods.shift,
                Message::ToggleComboMod(1)
            ),
            compact_toggle_button(
                tokens,
                "Alt",
                self.combo_mods.alt,
                Message::ToggleComboMod(2)
            ),
            compact_toggle_button(
                tokens,
                "Win",
                self.combo_mods.gui,
                Message::ToggleComboMod(3)
            ),
        ]
        .spacing(4);

        let custom_card = column![
            row![
                text(self.t("label.modifiers"))
                    .size(11)
                    .color(tokens.text_muted),
                hspace(),
                mod_buttons,
            ]
            .spacing(8)
            .align_y(Alignment::Center),
            row![
                dropdown(
                    tokens,
                    key_options,
                    Some(HidKeyOption(self.combo_key)),
                    Message::SelectComboKey
                )
                .text_size(12.0)
                .width(Length::Fill),
                accent_button(
                    tokens,
                    self.t("label.apply_shortcut"),
                    12,
                    [5, 10],
                    Message::ApplyComboShortcut,
                ),
            ]
            .spacing(6)
            .align_y(Alignment::Center),
            row![
                text(self.t("label.media_key"))
                    .size(11)
                    .color(tokens.text_muted),
                dropdown(
                    tokens,
                    media_options,
                    None::<MediaOption>,
                    Message::ApplyMediaKey
                )
                .placeholder(self.t("label.media_key"))
                .text_size(12.0)
                .width(Length::Fill),
            ]
            .spacing(8)
            .align_y(Alignment::Center),
        ]
        .spacing(7);

        let shortcut_title = format!(
            "{} · M{}",
            self.t("label.custom_shortcut"),
            selected_idx + 1
        );
        let right_col = scrollable(
            column![
                card(tokens, self.t("label.buttons"), list_body),
                style::card_with(
                    tokens,
                    12,
                    text(shortcut_title)
                        .size(12)
                        .color(tokens.text_muted)
                        .into(),
                    custom_card,
                ),
            ]
            .spacing(10),
        )
        .height(Length::Fill);

        if has_map {
            let left_col = self.mouse_map_column(tokens, &caps, count, selected_idx);
            row![container(left_col).width(Length::Fixed(230.0)), right_col,]
                .spacing(10)
                .height(Length::Fill)
                .into()
        } else {
            right_col.into()
        }
    }

    fn mouse_map_column(
        &self,
        tokens: Tokens,
        caps: &DeviceCapability,
        button_count: usize,
        selected_idx: usize,
    ) -> Element<'_, Message> {
        const MAP_W: f32 = 206.0;
        const SVG_W: f32 = 170.0;
        const SVG_H: f32 = 255.0;
        const PAD_X: f32 = (MAP_W - SVG_W) * 0.5;

        let handle = if tokens.is_dark {
            self.mouse_svg_dark.clone()
        } else {
            self.mouse_svg_light.clone()
        };

        let base_svg = container(
            svg(handle)
                .width(Length::Fixed(SVG_W))
                .height(Length::Fixed(SVG_H)),
        )
        .width(Length::Fixed(MAP_W))
        .height(Length::Fixed(SVG_H))
        .align_x(iced::alignment::Horizontal::Center);

        let mut layers: Vec<Element<'_, Message>> = vec![base_svg.into()];

        for &(btn_id, nx, ny) in caps.button_hotspots {
            let idx = btn_id.index();
            if idx >= button_count {
                continue;
            }
            let cx = PAD_X + nx * SVG_W;
            let cy = ny * SVG_H;
            let is_sel = idx == selected_idx;

            let dot_visual = container(
                container(text(""))
                    .width(Length::Fixed(10.0))
                    .height(Length::Fixed(10.0))
                    .style(move |_| container::Style {
                        background: Some(Background::Color(if is_sel {
                            tokens.accent
                        } else {
                            tokens.card_bg
                        })),
                        border: Border {
                            color: if is_sel {
                                tokens.accent_text
                            } else {
                                tokens.text_muted
                            },
                            width: 1.5,
                            radius: border::Radius::from(5.0),
                        },
                        ..container::Style::default()
                    }),
            )
            .width(Length::Fixed(20.0))
            .height(Length::Fixed(20.0))
            .center_x(Length::Fixed(20.0))
            .center_y(Length::Fixed(20.0))
            .style(move |_| container::Style {
                background: Some(Background::Color(if is_sel {
                    tokens.accent_soft
                } else {
                    Color {
                        a: 0.55,
                        ..tokens.window_bg
                    }
                })),
                border: Border {
                    color: if is_sel { tokens.accent } else { tokens.border },
                    width: if is_sel { 1.5 } else { 1.0 },
                    radius: border::Radius::from(10.0),
                },
                ..container::Style::default()
            });

            let dot_btn = button(dot_visual)
                .padding(0)
                .on_press(Message::SelectEditButton(ButtonTargetOption(idx)))
                .style(|_, _| button::Style {
                    background: None,
                    ..button::Style::default()
                });

            layers.push(
                container(dot_btn)
                    .padding(Padding {
                        top: (cy - 10.0).max(0.0),
                        left: (cx - 10.0).max(0.0),
                        right: 0.0,
                        bottom: 0.0,
                    })
                    .into(),
            );

            // Position the M1..M7 pill neatly next to its hotspot without overlapping the ring.
            let (pill_left, pill_top) = if nx < 0.42 {
                ((cx - 40.0).max(0.0), (cy - 9.0).max(0.0))
            } else if nx > 0.58 {
                ((cx + 12.0).min(MAP_W - 28.0), (cy - 9.0).max(0.0))
            } else if ny < 0.28 {
                ((cx - 14.0).max(0.0), (cy - 28.0).max(0.0))
            } else {
                ((cx - 14.0).max(0.0), (cy + 12.0).min(SVG_H - 18.0))
            };

            let pill_btn =
                button(
                    container(text(btn_id.label()).size(10).font(Font::MONOSPACE).color(
                        if is_sel {
                            tokens.accent_text
                        } else {
                            tokens.text
                        },
                    ))
                    .padding(Padding::from([1, 5]))
                    .style(move |_| container::Style {
                        background: Some(Background::Color(if is_sel {
                            tokens.accent
                        } else {
                            tokens.control_bg
                        })),
                        border: Border {
                            color: if is_sel { tokens.accent } else { tokens.border },
                            width: 1.0,
                            radius: border::Radius::from(5.0),
                        },
                        ..container::Style::default()
                    }),
                )
                .padding(0)
                .on_press(Message::SelectEditButton(ButtonTargetOption(idx)))
                .style(|_, _| button::Style {
                    background: None,
                    ..button::Style::default()
                });

            layers.push(
                container(pill_btn)
                    .padding(Padding {
                        top: pill_top,
                        left: pill_left,
                        right: 0.0,
                        bottom: 0.0,
                    })
                    .into(),
            );
        }

        let map_stack = stack(layers)
            .width(Length::Fixed(MAP_W))
            .height(Length::Fixed(SVG_H));

        let body = column![
            map_stack,
            divider(tokens),
            column![
                text(self.t("buttons.map_note"))
                    .size(10)
                    .color(tokens.text_muted),
                container(neutral_button(
                    tokens,
                    self.t("label.buttons_reset"),
                    11,
                    [5, 14],
                    Some(Message::ResetButtonsDefault),
                ))
                .width(Length::Fill)
                .align_x(iced::alignment::Horizontal::Center),
            ]
            .spacing(6)
            .align_x(iced::alignment::Horizontal::Center),
        ]
        .spacing(8)
        .align_x(Alignment::Center);

        card(tokens, self.t("buttons.device_map"), body)
    }

    fn macros_tab(&self, tokens: Tokens) -> Element<'_, Message> {
        let header = row![
            column![
                text(self.t("tab.macros")).size(16).color(tokens.text),
                text(self.t("macros.subtitle"))
                    .size(11)
                    .color(tokens.text_muted),
            ]
            .spacing(2),
            hspace(),
            accent_button(tokens, self.t("macros.new"), 12, [6, 12], Message::NewMacro,),
        ]
        .align_y(Alignment::Center);

        let lib_header = row![
            text(self.t("macros.library"))
                .size(12)
                .color(tokens.text_muted),
            hspace(),
            pill_badge(
                self.config.macros.len().to_string(),
                tokens.control_bg,
                tokens.text_muted,
                false,
            ),
        ]
        .align_y(Alignment::Center);

        let mut lib_list = column![].spacing(4);
        if self.config.macros.is_empty() {
            lib_list = lib_list.push(
                container(
                    text(self.t("macros.empty"))
                        .size(12)
                        .color(tokens.text_muted),
                )
                .padding(Padding::from([16, 4])),
            );
        } else {
            for (idx, item) in self.config.macros.iter().enumerate() {
                let is_sel = self.selected_macro_id == Some(item.id);
                let subline = format!(
                    "{} · {} {}",
                    item.trigger.label(),
                    item.action_count(),
                    self.t("macros.actions_suffix")
                );
                let row_inner = row![
                    column![
                        text(item.name.clone()).size(12).color(tokens.text),
                        text(subline)
                            .size(10)
                            .font(Font::MONOSPACE)
                            .color(tokens.text_muted),
                    ]
                    .spacing(2)
                    .width(Length::Fill),
                    text(format!("{:02}", idx + 1))
                        .size(10)
                        .font(Font::MONOSPACE)
                        .color(tokens.text_muted),
                ]
                .align_y(Alignment::Center);

                lib_list = lib_list.push(
                    button(row_inner)
                        .width(Length::Fill)
                        .padding(Padding::from([8, 10]))
                        .on_press(Message::SelectMacro(item.id))
                        .style(move |_, status| button::Style {
                            background: Some(Background::Color(if is_sel {
                                tokens.accent_soft
                            } else if matches!(status, button::Status::Hovered) {
                                tokens.control_hover
                            } else {
                                Color::TRANSPARENT
                            })),
                            border: Border {
                                color: if is_sel {
                                    tokens.accent
                                } else {
                                    tokens.divider
                                },
                                width: 1.0,
                                radius: border::Radius::from(7.0),
                            },
                            ..button::Style::default()
                        }),
                );
            }
        }

        let delete_msg = self.selected_macro_id.and_then(|id| {
            self.config
                .macros
                .iter()
                .any(|m| m.id == id)
                .then_some(Message::DeleteMacro(id))
        });
        let lib_body = column![
            scrollable(lib_list).height(Length::Fill),
            divider(tokens),
            row![
                text(self.t("macros.foot_note"))
                    .size(10)
                    .color(tokens.text_muted),
                hspace(),
                neutral_button(tokens, self.t("macros.delete"), 11, [4, 10], delete_msg,),
            ]
            .align_y(Alignment::Center),
        ]
        .spacing(8)
        .height(Length::Fill);
        let lib_card = container(style::card_with(tokens, 12, lib_header.into(), lib_body))
            .width(Length::Fixed(225.0))
            .height(Length::Fill);

        let editor_card: Element<'_, Message> = if let Some(draft) = self.macro_draft.as_ref() {
            let record_label = if self.macro_recording {
                self.t("macros.recording")
            } else {
                self.t("macros.record")
            };
            let record_btn = button(text(record_label).size(11).color(if self.macro_recording {
                tokens.accent_text
            } else {
                tokens.text
            }))
            .padding(Padding::from([5, 10]))
            .on_press(Message::ToggleMacroRecord)
            .style(move |_, status| button::Style {
                background: Some(Background::Color(if self.macro_recording {
                    tokens.danger
                } else if matches!(status, button::Status::Hovered) {
                    tokens.control_hover
                } else {
                    tokens.control_bg
                })),
                border: Border {
                    color: if self.macro_recording {
                        tokens.danger
                    } else {
                        tokens.border
                    },
                    width: 1.0,
                    radius: border::Radius::from(7.0),
                },
                ..button::Style::default()
            });

            let editor_header = row![
                column![
                    text(draft.name.clone()).size(13).color(tokens.text),
                    text(draft.trigger.label())
                        .size(10)
                        .color(tokens.text_muted),
                ]
                .spacing(1),
                hspace(),
                record_btn,
            ]
            .align_y(Alignment::Center);

            let triggers: Vec<MacroTriggerOption> = MacroTrigger::ALL
                .iter()
                .copied()
                .map(MacroTriggerOption)
                .collect();
            let meta_row = row![
                column![
                    text(self.t("macros.name"))
                        .size(10)
                        .color(tokens.text_muted),
                    text_input("", &draft.name)
                        .on_input(Message::MacroName)
                        .size(12)
                        .width(Length::Fill),
                ]
                .spacing(4)
                .width(Length::Fill),
                column![
                    text(self.t("macros.trigger"))
                        .size(10)
                        .color(tokens.text_muted),
                    dropdown(
                        tokens,
                        triggers,
                        Some(MacroTriggerOption(draft.trigger)),
                        Message::MacroTriggerSelect,
                    )
                    .text_size(12.0)
                    .width(Length::Fixed(130.0)),
                ]
                .spacing(4),
            ]
            .spacing(10);

            let target_options = macro_target_options();
            let mut steps_col = column![].spacing(4);
            for (idx, step) in draft.steps.iter().enumerate() {
                let kind_label = match step {
                    MacroStep::Down { .. } => self.t("macros.step.down"),
                    MacroStep::Up { .. } => self.t("macros.step.up"),
                    MacroStep::Delay { .. } => self.t("macros.step.delay"),
                };
                let target_widget: Element<'_, Message> = match step {
                    MacroStep::Down { target, .. } | MacroStep::Up { target, .. } => {
                        let mut opts = target_options.clone();
                        let sel = MacroTargetOption(*target);
                        if !opts.contains(&sel) {
                            opts.insert(0, sel);
                        }
                        dropdown(tokens, opts, Some(sel), move |opt| {
                            Message::SetMacroStepTarget(idx, opt)
                        })
                        .text_size(11.0)
                        .width(Length::Fill)
                        .into()
                    }
                    MacroStep::Delay { .. } => container(
                        text("—")
                            .size(11)
                            .font(Font::MONOSPACE)
                            .color(tokens.text_muted),
                    )
                    .padding(Padding::from([5, 8]))
                    .width(Length::Fill)
                    .style(move |_| container::Style {
                        background: Some(Background::Color(tokens.control_bg)),
                        border: Border {
                            color: tokens.border,
                            width: 1.0,
                            radius: border::Radius::from(7.0),
                        },
                        ..container::Style::default()
                    })
                    .into(),
                };
                let delay_str = self
                    .macro_delay_inputs
                    .get(idx)
                    .map(String::as_str)
                    .unwrap_or("0");

                steps_col = steps_col.push(
                    row![
                        text(format!("{:02} · {kind_label}", idx + 1))
                            .size(11)
                            .font(Font::MONOSPACE)
                            .color(tokens.text_muted)
                            .width(Length::Fixed(110.0)),
                        target_widget,
                        text_input("0", delay_str)
                            .on_input(move |v| Message::SetMacroStepDelay(idx, v))
                            .size(11)
                            .width(Length::Fixed(52.0)),
                        text("ms").size(10).color(tokens.text_muted),
                        neutral_button(
                            tokens,
                            "×",
                            11,
                            [4, 7],
                            Some(Message::RemoveMacroStep(idx)),
                        ),
                    ]
                    .spacing(6)
                    .align_y(Alignment::Center),
                );
            }

            let actions_hdr = row![
                text(self.t("macros.actions"))
                    .size(10)
                    .color(tokens.text_muted),
                hspace(),
                text(format!(
                    "{} {}",
                    draft.steps.len(),
                    self.t("macros.steps_suffix")
                ))
                .size(10)
                .color(tokens.text_muted),
            ]
            .align_y(Alignment::Center);

            let editor_body = column![
                meta_row,
                divider(tokens),
                actions_hdr,
                scrollable(steps_col).height(Length::Fill),
                row![
                    neutral_button(
                        tokens,
                        self.t("macros.add_step"),
                        11,
                        [5, 10],
                        Some(Message::AddMacroStep),
                    ),
                    neutral_button(
                        tokens,
                        self.t("macros.add_delay"),
                        11,
                        [5, 10],
                        Some(Message::AddMacroDelay),
                    ),
                ]
                .spacing(6),
                divider(tokens),
                row![
                    text(format!(
                        "{} {}",
                        draft.total_duration_ms(),
                        self.t("macros.total_suffix")
                    ))
                    .size(11)
                    .color(tokens.text_muted),
                    hspace(),
                    accent_button(
                        tokens,
                        self.t("macros.save"),
                        12,
                        [6, 14],
                        Message::SaveMacro,
                    ),
                ]
                .align_y(Alignment::Center),
            ]
            .spacing(8)
            .height(Length::Fill);

            style::card_with(tokens, 12, editor_header.into(), editor_body)
        } else {
            card(
                tokens,
                self.t("tab.macros"),
                container(
                    text(self.t("macros.select_prompt"))
                        .size(12)
                        .color(tokens.text_muted),
                )
                .padding(Padding::from([24, 8])),
            )
        };

        column![
            header,
            row![
                lib_card,
                container(editor_card)
                    .width(Length::Fill)
                    .height(Length::Fill)
            ]
            .spacing(10)
            .height(Length::Fill),
        ]
        .spacing(10)
        .height(Length::Fill)
        .into()
    }

    fn lighting(&self, tokens: Tokens) -> Element<'_, Message> {
        let mut mode_row = row![].spacing(6).width(Length::Fill);
        for (mode_id, key) in [
            (0u8, "light.off"),
            (2u8, "light.loop"),
            (1u8, "light.static"),
            (3u8, "light.dpi"),
        ] {
            mode_row = mode_row.push(segmented_button(
                tokens,
                self.t(key),
                self.lighting.mode == mode_id,
                false,
                Message::LightPreset(mode_id),
            ));
        }

        // Official 8 hardware 3-bit RGB palette slots (White, Red, Green, Blue, Yellow, Cyan, Magenta, Off).
        let active_bits = self.lighting.color_bits();
        let mut swatches = row![].spacing(8).align_y(Alignment::Center);
        for bits in [7u8, 4, 2, 1, 6, 3, 5, 0] {
            let rgb = Lighting::rgb_from_bits(bits);
            let swatch = Color::from_rgb8(rgb.r, rgb.g, rgb.b);
            let active = active_bits == bits;
            swatches = swatches.push(
                button(
                    container(text(""))
                        .width(Length::Fixed(20.0))
                        .height(Length::Fixed(20.0))
                        .style(move |_| container::Style {
                            background: Some(Background::Color(swatch)),
                            border: Border {
                                color: if active { tokens.text } else { tokens.border },
                                width: if active { 2.0 } else { 1.0 },
                                radius: border::Radius::from(10.0),
                            },
                            ..container::Style::default()
                        }),
                )
                .on_press(Message::LightColorBits(bits))
                .padding(0)
                .style(|_, _| button::Style {
                    background: None,
                    ..button::Style::default()
                }),
            );
        }

        let body = column![
            with_tooltip(
                tokens,
                toggle_row(
                    tokens,
                    self.t("light.auto_off"),
                    self.lighting.auto_off,
                    Message::LightAutoOff(!self.lighting.auto_off),
                ),
                self.t("tip.light_auto_off"),
            ),
            divider(tokens),
            text(self.t("label.mode")).size(11).color(tokens.text_muted),
            with_tooltip(tokens, mode_row, self.t("tip.light_mode")),
            with_tooltip(
                tokens,
                labeled_slider(
                    tokens,
                    self.t("label.brightness"),
                    format!("{}%", self.lighting.brightness),
                    0..=100u8,
                    self.lighting.brightness,
                    Message::Brightness,
                ),
                self.t("tip.light_brightness"),
            ),
            text(self.t("label.color"))
                .size(11)
                .color(tokens.text_muted),
            row![
                swatches,
                hspace(),
                text_input("#1E90FF", &self.color_hex)
                    .on_input(Message::ColorHex)
                    .font(Font::MONOSPACE)
                    .size(12)
                    .width(Length::Fixed(96.0)),
            ]
            .align_y(Alignment::Center),
        ]
        .spacing(10);

        scrollable(card(tokens, self.t("label.lighting"), body))
            .height(Length::Fill)
            .into()
    }

    fn profiles(&self, tokens: Tokens) -> Element<'_, Message> {
        let mut root = column![].spacing(10);

        if self.state.active_rule.is_some() {
            root = root.push(
                container(
                    row![
                        pill_badge(
                            self.t("label.auto"),
                            tokens.accent,
                            tokens.accent_text,
                            true,
                        ),
                        text(self.t("label.auto_flash_hint"))
                            .size(11)
                            .color(tokens.text),
                    ]
                    .spacing(8)
                    .align_y(Alignment::Center),
                )
                .padding(Padding::from([8, 12]))
                .width(Length::Fill)
                .style(move |_| container::Style {
                    background: Some(Background::Color(tokens.accent_soft)),
                    border: Border {
                        color: tokens.accent,
                        width: 1.0,
                        radius: border::Radius::from(8.0),
                    },
                    ..container::Style::default()
                }),
            );
        }

        // Saved software profiles card
        let mut profile_list = column![].spacing(6);
        if self.profiles.is_empty() {
            profile_list =
                profile_list.push(text(self.t("label.none")).size(12).color(tokens.text_muted));
        }
        for (i, profile) in self.profiles.iter().enumerate() {
            if i > 0 {
                profile_list = profile_list.push(divider(tokens));
            }
            let is_active = self.state.active_profile.as_deref() == Some(profile.id.as_str());
            let summary = profile
                .mouse
                .as_ref()
                .map(|m| format!("{} DPI · {} Hz", m.cpi_x, m.polling_rate))
                .unwrap_or_else(|| profile.model_id.clone());

            let model_label = find_model_by_id(&profile.model_id)
                .map(|m| short_model_name(m.name))
                .unwrap_or_else(|| profile.model_id.clone());
            let mut row_items = row![
                text(profile.name.clone()).size(12).color(tokens.text),
                pill_badge(&model_label, tokens.control_bg, tokens.text_muted, false),
                text(summary)
                    .size(11)
                    .font(Font::MONOSPACE)
                    .color(tokens.text_muted),
            ]
            .spacing(6)
            .align_y(Alignment::Center);

            if is_active {
                row_items = row_items.push(pill_badge(
                    self.t("label.active"),
                    tokens.accent_soft,
                    tokens.accent,
                    false,
                ));
            }
            row_items = row_items
                .push(hspace())
                .push(with_tooltip(
                    tokens,
                    neutral_button(
                        tokens,
                        self.t("label.apply"),
                        11,
                        [4, 9],
                        Some(Message::ApplyProfile(profile.id.clone())),
                    ),
                    self.t("tip.profile_apply"),
                ))
                .push(with_tooltip(
                    tokens,
                    neutral_button(
                        tokens,
                        self.t("label.update"),
                        11,
                        [4, 9],
                        Some(Message::UpdateProfile(profile.id.clone())),
                    ),
                    self.t("tip.profile_update"),
                ))
                .push(neutral_button(
                    tokens,
                    self.t("label.delete"),
                    11,
                    [4, 9],
                    Some(Message::DeleteProfile(profile.id.clone())),
                ));
            profile_list = profile_list.push(row_items.padding(Padding::from([2, 0])));
        }

        let mut save_row = row![
            text_input(self.t("label.name"), &self.profile_name)
                .on_input(Message::ProfileName)
                .on_submit(Message::SaveProfile)
                .size(12),
            accent_button(
                tokens,
                self.t("label.save_current"),
                12,
                [6, 12],
                Message::SaveProfile,
            ),
            with_tooltip(
                tokens,
                neutral_button(
                    tokens,
                    self.t("label.create_default"),
                    12,
                    [6, 10],
                    Some(Message::CreateDefaultProfile),
                ),
                self.t("tip.create_default"),
            ),
        ]
        .spacing(8)
        .align_y(Alignment::Center);
        if self.save_feedback_until.is_some() {
            save_row = save_row.push(pill_badge(
                self.t("status.saved"),
                Color {
                    a: 0.16,
                    ..tokens.success
                },
                tokens.success,
                true,
            ));
        }

        root = root.push(card(
            tokens,
            self.t("label.profiles"),
            column![profile_list, divider(tokens), save_row].spacing(10),
        ));

        // Titan Control style Monitored applications card
        root = root.push(self.monitored_apps_card(tokens));

        // Onboard & device maintenance card
        let (slot_count, active_slot) = self
            .current_device()
            .map(|d| (d.onboard_slots.max(1), d.onboard_index))
            .unwrap_or((1, 0));
        let slot_options: Vec<OnboardSlotOption> = (0..slot_count)
            .map(|slot| OnboardSlotOption {
                slot,
                active: slot == active_slot,
            })
            .collect();
        let selected_slot_opt = slot_options
            .iter()
            .find(|opt| opt.slot == self.target_onboard_slot)
            .copied()
            .or_else(|| slot_options.first().copied());

        let maintenance = row![
            text(self.t("label.onboard_slot"))
                .size(11)
                .color(tokens.text_muted),
            dropdown(
                tokens,
                slot_options,
                selected_slot_opt,
                Message::SelectOnboardSlot,
            )
            .text_size(12.0)
            .width(Length::Fixed(96.0)),
            with_tooltip(
                tokens,
                neutral_button(
                    tokens,
                    self.t("label.save_onboard"),
                    12,
                    [6, 12],
                    Some(Message::SaveOnboard),
                ),
                self.t("tip.save_onboard"),
            ),
            with_tooltip(
                tokens,
                neutral_button(
                    tokens,
                    self.t("label.restore"),
                    12,
                    [6, 12],
                    Some(Message::Restore),
                ),
                self.t("tip.restore"),
            ),
            with_tooltip(
                tokens,
                neutral_button(
                    tokens,
                    self.t("label.reboot"),
                    12,
                    [6, 12],
                    Some(Message::Reboot),
                ),
                self.t("tip.reboot"),
            ),
        ]
        .spacing(8)
        .align_y(Alignment::Center);
        root = root.push(card(tokens, self.t("label.onboard"), maintenance));

        scrollable(root).height(Length::Fill).into()
    }

    fn monitored_apps_card(&self, tokens: Tokens) -> Element<'_, Message> {
        let default_options = self.profile_options(true);
        let default_selected = default_options
            .iter()
            .find(|opt| opt.id == self.config.auto_profiles_default)
            .cloned();

        let locate_row = with_tooltip(
            tokens,
            row![
                text(self.t("label.locate_apps"))
                    .size(12)
                    .color(tokens.text),
                hspace(),
                neutral_button(
                    tokens,
                    self.t("label.browse"),
                    11,
                    [5, 14],
                    Some(Message::LocateAppsBrowse),
                ),
            ]
            .align_y(Alignment::Center),
            self.t("tip.locate_apps"),
        );

        let browse_exe_row = with_tooltip(
            tokens,
            row![
                text(self.t("label.add_exe")).size(12).color(tokens.text),
                hspace(),
                neutral_button(
                    tokens,
                    self.t("label.browse"),
                    11,
                    [5, 14],
                    Some(Message::BrowseExeFile),
                ),
            ]
            .align_y(Alignment::Center),
            self.t("tip.add_exe"),
        );

        let mut content = column![
            toggle_row(
                tokens,
                self.t("label.auto_profiles"),
                self.config.auto_profiles_enabled,
                Message::AutoProfiles(!self.config.auto_profiles_enabled),
            ),
            row![
                text(self.t("label.default_profile"))
                    .size(12)
                    .color(tokens.text_muted),
                text(if self.profiles.is_empty() {
                    self.t("label.no_profiles_saved")
                } else {
                    ""
                })
                .size(10)
                .color(tokens.text_muted),
                hspace(),
                dropdown(
                    tokens,
                    default_options,
                    default_selected,
                    Message::DefaultProfile,
                )
                .text_size(11.0)
                .width(Length::Fixed(180.0)),
            ]
            .spacing(6)
            .align_y(Alignment::Center),
            divider(tokens),
            locate_row,
            divider(tokens),
            browse_exe_row,
        ]
        .spacing(8);

        if self.show_app_picker {
            content = content.push(self.app_picker_panel(tokens));
        }

        content = content.push(divider(tokens));

        let profile_choices = self.profile_options(false);
        let trigger_choices = vec![
            TriggerOption(TriggerMode::WhileProcessRunning),
            TriggerOption(TriggerMode::FocusBased),
        ];

        let mut rules_col = column![].spacing(6);
        if self.config.rules.is_empty() {
            rules_col = rules_col.push(
                text(self.t("label.no_rules"))
                    .size(12)
                    .color(tokens.text_muted),
            );
        }
        let rule_count = self.config.rules.len();
        for (idx, rule) in self.config.rules.iter().enumerate() {
            if idx > 0 {
                rules_col = rules_col.push(divider(tokens));
            }
            let rule_id_toggle = rule.id.clone();
            let rule_id_profile = rule.id.clone();
            let rule_id_trigger = rule.id.clone();
            let rule_id_delete = rule.id.clone();

            let bound_profile_id = rule.profiles.first().map(|rp| rp.profile_id.clone());
            let selected_profile = profile_choices
                .iter()
                .find(|opt| opt.id == bound_profile_id)
                .cloned();

            rules_col = rules_col.push(
                row![
                    pill_toggle(tokens, rule.enabled, Message::ToggleRule(rule_id_toggle)),
                    column![
                        text(rule.name.clone()).size(12).color(tokens.text),
                        text(rule.app.exe.clone())
                            .size(10)
                            .font(Font::MONOSPACE)
                            .color(tokens.text_muted),
                    ]
                    .width(Length::Fill),
                    dropdown(
                        tokens,
                        profile_choices.clone(),
                        selected_profile,
                        move |opt| Message::SetRuleProfile(rule_id_profile.clone(), opt),
                    )
                    .text_size(11.0)
                    .width(Length::Fixed(115.0)),
                    dropdown(
                        tokens,
                        trigger_choices.clone(),
                        Some(TriggerOption(rule.trigger)),
                        move |opt| Message::SetRuleTrigger(rule_id_trigger.clone(), opt),
                    )
                    .text_size(11.0)
                    .width(Length::Fixed(105.0)),
                    with_tooltip(
                        tokens,
                        pill_badge("?", tokens.control_bg, tokens.text_muted, false),
                        self.t("tip.trigger"),
                    ),
                    neutral_button(
                        tokens,
                        "↑",
                        11,
                        [3, 6],
                        (idx > 0).then_some(Message::MoveRuleUp(idx)),
                    ),
                    neutral_button(
                        tokens,
                        "↓",
                        11,
                        [3, 6],
                        (idx + 1 < rule_count).then_some(Message::MoveRuleDown(idx)),
                    ),
                    neutral_button(
                        tokens,
                        "×",
                        11,
                        [3, 7],
                        Some(Message::DeleteRule(rule_id_delete)),
                    ),
                ]
                .spacing(5)
                .align_y(Alignment::Center),
            );
        }
        content = content.push(rules_col);

        // Compact manual entry fallback
        let manual_row = row![
            text_input(self.t("label.rule_exe"), &self.rule_exe)
                .on_input(Message::RuleExe)
                .size(11)
                .width(Length::Fill),
            text_input(self.t("label.rule_name"), &self.rule_name)
                .on_input(Message::RuleName)
                .size(11)
                .width(Length::Fixed(120.0)),
            dropdown(
                tokens,
                trigger_choices,
                Some(TriggerOption(self.rule_trigger)),
                Message::RuleTrigger,
            )
            .text_size(11.0)
            .width(Length::Fixed(108.0)),
            neutral_button(
                tokens,
                self.t("label.add_rule"),
                11,
                [5, 10],
                Some(Message::AddManualRule),
            ),
        ]
        .spacing(6)
        .align_y(Alignment::Center);

        content = content.push(divider(tokens)).push(manual_row);
        card(tokens, self.t("label.monitored_apps"), content)
    }

    fn app_picker_panel(&self, tokens: Tokens) -> Element<'_, Message> {
        let needle = self.app_search.trim().to_ascii_lowercase();
        let matches: Vec<&DiscoveredApp> = self
            .discovered_apps
            .iter()
            .filter(|app| {
                needle.is_empty()
                    || app.name.to_ascii_lowercase().contains(&needle)
                    || app.process.to_ascii_lowercase().contains(&needle)
            })
            .take(40)
            .collect();

        let mut list = column![].spacing(4);
        if matches.is_empty() {
            list = list.push(
                text(self.t("label.no_apps_found"))
                    .size(11)
                    .color(tokens.text_muted),
            );
        }
        for app_entry in matches {
            let entry_clone = app_entry.clone();
            list = list.push(
                button(
                    row![
                        text(app_entry.name.clone()).size(12).color(tokens.text),
                        text(app_entry.process.clone())
                            .size(11)
                            .font(Font::MONOSPACE)
                            .color(tokens.text_muted),
                        hspace(),
                        pill_badge(
                            app_entry.source,
                            tokens.control_bg,
                            tokens.text_muted,
                            false,
                        ),
                    ]
                    .spacing(8)
                    .align_y(Alignment::Center),
                )
                .on_press(Message::PickDiscoveredApp(entry_clone))
                .width(Length::Fill)
                .padding(Padding::from([5, 8]))
                .style(move |_, status| button::Style {
                    background: Some(Background::Color(
                        if matches!(status, button::Status::Hovered) {
                            tokens.control_hover
                        } else {
                            tokens.card_bg
                        },
                    )),
                    border: Border {
                        color: tokens.border,
                        width: 1.0,
                        radius: border::Radius::from(6.0),
                    },
                    ..button::Style::default()
                }),
            );
        }

        container(
            column![
                row![
                    text_input(self.t("label.search_apps"), &self.app_search)
                        .on_input(Message::AppSearch)
                        .size(12)
                        .width(Length::Fill),
                    neutral_button(
                        tokens,
                        self.t("label.close"),
                        11,
                        [5, 10],
                        Some(Message::LocateAppsClose),
                    ),
                ]
                .spacing(6)
                .align_y(Alignment::Center),
                scrollable(list).height(Length::Fixed(160.0)),
            ]
            .spacing(8),
        )
        .padding(10)
        .width(Length::Fill)
        .style(move |_| container::Style {
            background: Some(Background::Color(tokens.window_bg)),
            border: Border {
                color: tokens.accent,
                width: 1.0,
                radius: border::Radius::from(8.0),
            },
            ..container::Style::default()
        })
        .into()
    }

    fn settings(&self, tokens: Tokens) -> Element<'_, Message> {
        let mut swatches = row![].spacing(8).align_y(Alignment::Center);
        for (_name, rgb) in ACCENT_PRESETS {
            let color = Color::from_rgb8(rgb.r, rgb.g, rgb.b);
            let selected = self.config.accent == rgb;
            swatches = swatches.push(
                button(
                    container(text(""))
                        .width(Length::Fixed(20.0))
                        .height(Length::Fixed(20.0))
                        .style(move |_| container::Style {
                            background: Some(Background::Color(color)),
                            border: Border {
                                color: if selected { tokens.text } else { tokens.border },
                                width: if selected { 2.0 } else { 1.0 },
                                radius: border::Radius::from(10.0),
                            },
                            ..container::Style::default()
                        }),
                )
                .on_press(Message::AccentPreset(rgb))
                .padding(0)
                .style(|_, _| button::Style {
                    background: None,
                    ..button::Style::default()
                }),
            );
        }

        let appearance = card(
            tokens,
            self.t("label.theme"),
            column![
                row![
                    text(self.t("label.theme")).size(12).color(tokens.text),
                    hspace(),
                    dropdown(
                        tokens,
                        vec![
                            ThemeOption(ThemeChoice::System),
                            ThemeOption(ThemeChoice::Light),
                            ThemeOption(ThemeChoice::Dark),
                        ],
                        Some(ThemeOption(self.theme_choice)),
                        Message::Theme,
                    )
                    .text_size(12.0)
                    .width(Length::Fixed(160.0)),
                ]
                .align_y(Alignment::Center),
                divider(tokens),
                row![
                    text(self.t("label.accent")).size(12).color(tokens.text),
                    hspace(),
                    swatches,
                ]
                .align_y(Alignment::Center),
                divider(tokens),
                row![
                    text(self.t("label.language")).size(12).color(tokens.text),
                    hspace(),
                    dropdown(
                        tokens,
                        vec![
                            LangOption(Language::System),
                            LangOption(Language::En),
                            LangOption(Language::Ru),
                        ],
                        Some(LangOption(self.config.language)),
                        Message::Language,
                    )
                    .text_size(12.0)
                    .width(Length::Fixed(160.0)),
                ]
                .align_y(Alignment::Center),
            ]
            .spacing(8),
        );

        let behaviour = card(
            tokens,
            self.t("label.settings"),
            column![
                with_tooltip(
                    tokens,
                    toggle_row(
                        tokens,
                        self.t("label.autostart"),
                        self.config.launch_at_startup,
                        Message::Autostart(!self.config.launch_at_startup),
                    ),
                    self.t("tip.autostart"),
                ),
                divider(tokens),
                with_tooltip(
                    tokens,
                    toggle_row(
                        tokens,
                        self.t("label.start_minimized"),
                        self.config.start_minimized,
                        Message::StartMinimized(!self.config.start_minimized),
                    ),
                    self.t("tip.start_minimized"),
                ),
                divider(tokens),
                with_tooltip(
                    tokens,
                    toggle_row(
                        tokens,
                        self.t("label.notifications"),
                        self.config.notifications,
                        Message::Notifications(!self.config.notifications),
                    ),
                    self.t("tip.notifications"),
                ),
                divider(tokens),
                with_tooltip(
                    tokens,
                    toggle_row(
                        tokens,
                        self.t("label.pause"),
                        self.config.auto_profiles_paused,
                        Message::Pause(!self.config.auto_profiles_paused),
                    ),
                    self.t("tip.pause"),
                ),
                divider(tokens),
                with_tooltip(
                    tokens,
                    toggle_row(
                        tokens,
                        self.t("label.show_debug"),
                        self.config.debug_tab,
                        Message::ShowDebug(!self.config.debug_tab),
                    ),
                    self.t("tip.show_debug"),
                ),
                divider(tokens),
                with_tooltip(
                    tokens,
                    row![
                        text(self.t("debug.mode")).size(12).color(tokens.text),
                        hspace(),
                        segmented_button(
                            tokens,
                            self.t("debug.mode.off"),
                            self.config.debug_mode == DebugMode::Off,
                            false,
                            Message::SetDebugMode(DebugMode::Off),
                        ),
                        segmented_button(
                            tokens,
                            self.t("debug.mode.standard"),
                            self.config.debug_mode == DebugMode::Standard,
                            false,
                            Message::SetDebugMode(DebugMode::Standard),
                        ),
                        segmented_button(
                            tokens,
                            self.t("debug.mode.developer"),
                            self.config.debug_mode == DebugMode::Developer,
                            false,
                            Message::SetDebugMode(DebugMode::Developer),
                        ),
                    ]
                    .spacing(6)
                    .align_y(Alignment::Center),
                    self.t("tip.debug_mode"),
                ),
                divider(tokens),
                with_tooltip(
                    tokens,
                    row![
                        text(self.t("label.stop_daemon"))
                            .size(12)
                            .color(tokens.text),
                        hspace(),
                        neutral_button(
                            tokens,
                            self.t("label.stop_btn"),
                            11,
                            [5, 12],
                            Some(Message::ShutdownAll),
                        ),
                    ]
                    .align_y(Alignment::Center),
                    self.t("tip.stop_daemon"),
                ),
            ]
            .spacing(6),
        );

        scrollable(column![appearance, behaviour].spacing(10))
            .height(Length::Fill)
            .into()
    }

    fn debug_tab(&self, tokens: Tokens) -> Element<'_, Message> {
        let mode_row = with_tooltip(
            tokens,
            row![
                segmented_button(
                    tokens,
                    self.t("debug.mode.standard"),
                    self.config.debug_mode != DebugMode::Developer && !self.debug_flag,
                    false,
                    Message::SetDebugMode(DebugMode::Standard),
                ),
                segmented_button(
                    tokens,
                    self.t("debug.mode.developer"),
                    self.debug_flag || self.config.debug_mode == DebugMode::Developer,
                    false,
                    Message::SetDebugMode(DebugMode::Developer),
                ),
            ]
            .spacing(5)
            .align_y(Alignment::Center),
            self.t("tip.debug_mode"),
        );

        let top_controls = row![
            text(self.t("debug.title"))
                .size(12)
                .color(tokens.text_muted),
            hspace(),
            mode_row,
            neutral_button(
                tokens,
                self.t("label.refresh"),
                11,
                [4, 9],
                Some(Message::PollDebug),
            ),
            neutral_button(
                tokens,
                if self.copied_notice {
                    self.t("debug.copied")
                } else {
                    self.t("debug.copy")
                },
                11,
                [4, 9],
                Some(Message::CopyDebug),
            ),
            neutral_button(
                tokens,
                self.t("debug.clear"),
                11,
                [4, 9],
                Some(Message::ClearDebug),
            ),
        ]
        .spacing(6)
        .align_y(Alignment::Center);

        let filter_row = row![
            segmented_button(
                tokens,
                self.t("debug.filter.all"),
                self.debug_filter == DebugFilter::All,
                false,
                Message::SetDebugFilter(DebugFilter::All),
            ),
            segmented_button(
                tokens,
                self.t("debug.filter.hid"),
                self.debug_filter == DebugFilter::Hid,
                false,
                Message::SetDebugFilter(DebugFilter::Hid),
            ),
            segmented_button(
                tokens,
                self.t("debug.filter.trace"),
                self.debug_filter == DebugFilter::Trace,
                false,
                Message::SetDebugFilter(DebugFilter::Trace),
            ),
            segmented_button(
                tokens,
                self.t("debug.filter.ipc"),
                self.debug_filter == DebugFilter::Ipc,
                false,
                Message::SetDebugFilter(DebugFilter::Ipc),
            ),
            segmented_button(
                tokens,
                self.t("debug.filter.system"),
                self.debug_filter == DebugFilter::System,
                false,
                Message::SetDebugFilter(DebugFilter::System),
            ),
            hspace(),
            segmented_button(
                tokens,
                if self.debug_live {
                    "Live ●"
                } else {
                    "Paused"
                },
                self.debug_live,
                false,
                Message::ToggleDebugLive,
            ),
        ]
        .spacing(5)
        .align_y(Alignment::Center);

        let tray_line = match &self.state.tray_error {
            Some(err) => format!("Tray: ERROR ({err})"),
            None => "Tray: OK".to_owned(),
        };
        let header = column![
            top_controls,
            filter_row,
            row![
                text(format!(
                    "{}: {}",
                    self.t("debug.log_file"),
                    self.log_path_display
                ))
                .size(10)
                .font(Font::MONOSPACE)
                .color(tokens.text_muted),
                hspace(),
                text(tray_line).size(10).font(Font::MONOSPACE).color(
                    if self.state.tray_error.is_some() {
                        tokens.danger
                    } else {
                        tokens.success
                    }
                ),
            ]
            .spacing(8)
            .align_y(Alignment::Center),
        ]
        .spacing(6)
        .into();

        let filtered: Vec<&PacketLogEntry> = self
            .packets
            .iter()
            .rev()
            .filter(|entry| self.debug_filter.matches(entry.direction))
            .collect();

        let mut list = column![].spacing(4);
        if filtered.is_empty() {
            list = list.push(
                text(self.t("debug.empty"))
                    .size(12)
                    .color(tokens.text_muted),
            );
        }
        for entry in filtered {
            let (dir_label, dir_bg, dir_fg) = match entry.direction {
                PacketDirection::Tx => ("TX", tokens.accent_soft, tokens.accent),
                PacketDirection::Rx => (
                    "RX",
                    Color {
                        a: 0.16,
                        ..tokens.success
                    },
                    tokens.success,
                ),
                PacketDirection::Ipc => (
                    "IPC",
                    Color {
                        a: 0.16,
                        ..Color::from_rgb8(0x8B, 0x5C, 0xF6)
                    },
                    Color::from_rgb8(0xA7, 0x8B, 0xFA),
                ),
                PacketDirection::Watcher => (
                    "WATCH",
                    Color {
                        a: 0.16,
                        ..Color::from_rgb8(0xF5, 0x9E, 0x0B)
                    },
                    Color::from_rgb8(0xFB, 0xBF, 0x24),
                ),
                PacketDirection::Profile => (
                    "PROF",
                    Color {
                        a: 0.16,
                        ..Color::from_rgb8(0x14, 0xB8, 0xA6)
                    },
                    Color::from_rgb8(0x2D, 0xD4, 0xBF),
                ),
                PacketDirection::System => {
                    let is_err = entry.device == "ERROR" || entry.device == "WARN";
                    let fg = if is_err {
                        tokens.danger
                    } else {
                        tokens.text_muted
                    };
                    (
                        "SYS",
                        Color {
                            a: if is_err { 0.18 } else { 0.35 },
                            ..if is_err {
                                tokens.danger
                            } else {
                                tokens.control_bg
                            }
                        },
                        fg,
                    )
                }
            };
            list = list.push(
                container(
                    column![
                        row![
                            pill_badge(dir_label, dir_bg, dir_fg, true),
                            text(entry.summary.clone()).size(11).color(tokens.text),
                            hspace(),
                            text(entry.device.clone()).size(10).color(tokens.text_muted),
                        ]
                        .spacing(6)
                        .align_y(Alignment::Center),
                        text(entry.hex.clone())
                            .size(10)
                            .font(Font::MONOSPACE)
                            .color(tokens.text_muted),
                    ]
                    .spacing(3),
                )
                .padding(Padding::from([5, 8]))
                .width(Length::Fill)
                .style(move |_| container::Style {
                    background: Some(Background::Color(tokens.window_bg)),
                    border: Border {
                        color: tokens.border,
                        width: 1.0,
                        radius: border::Radius::from(6.0),
                    },
                    ..container::Style::default()
                }),
            );
        }

        style::card_with(tokens, 12, header, scrollable(list).height(Length::Fill))
    }

    fn profile_options(&self, include_previous: bool) -> Vec<ProfileOption> {
        let mut options = Vec::new();
        if include_previous {
            options.push(ProfileOption {
                id: None,
                label: self.t("label.previous_profile").to_owned(),
            });
        }
        for profile in &self.profiles {
            options.push(ProfileOption {
                id: Some(profile.id.clone()),
                label: profile.name.clone(),
            });
        }
        options
    }

    fn titlebar(&self, tokens: Tokens) -> Element<'_, Message> {
        let mut left = row![
            svg(self.title_icon.clone())
                .width(Length::Fixed(18.0))
                .height(Length::Fixed(18.0)),
            text("OpenRawmHub").size(12).color(tokens.text),
        ]
        .spacing(8)
        .align_y(Alignment::Center);
        if self.mock {
            left = left.push(pill_badge(
                self.t("status.mock"),
                tokens.accent_soft,
                tokens.accent,
                true,
            ));
        }

        let drag_region = mouse_area(
            container(row![left, hspace()].align_y(Alignment::Center))
                .padding(Padding::from([0, 10]))
                .width(Length::Fill)
                .height(Length::Fill)
                .align_y(iced::alignment::Vertical::Center),
        )
        .on_press(Message::TitlePress);

        let window_controls = row![
            with_tooltip(
                tokens,
                titlebar_button(tokens, "─", false, Message::MinimizeWindow),
                self.t("tip.title_min"),
            ),
            with_tooltip(
                tokens,
                titlebar_button(tokens, "□", false, Message::MaximizeWindow),
                self.t("tip.title_max"),
            ),
            with_tooltip(
                tokens,
                titlebar_button(tokens, "×", true, Message::CloseWindow),
                self.t("tip.title_close"),
            ),
        ]
        .spacing(2)
        .align_y(Alignment::Center);

        container(
            row![drag_region, window_controls]
                .width(Length::Fill)
                .height(Length::Fixed(32.0))
                .padding(Padding::from([0, 4]))
                .align_y(Alignment::Center),
        )
        .width(Length::Fill)
        .style(move |_| container::Style {
            background: Some(Background::Color(tokens.sidebar_bg)),
            border: Border {
                color: tokens.border,
                width: 0.0,
                radius: border::Radius::default(),
            },
            ..container::Style::default()
        })
        .into()
    }

    fn view(&self) -> Element<'_, Message> {
        let tokens = self.tokens();
        let content: Element<'_, Message> = match self.tab {
            Tab::Performance => self.performance(tokens),
            Tab::Buttons => self.buttons_tab(tokens),
            Tab::Lighting => self.lighting(tokens),
            Tab::Macros => self.macros_tab(tokens),
            Tab::Profiles => self.profiles(tokens),
            Tab::Settings => self.settings(tokens),
            Tab::Debug => self.debug_tab(tokens),
        };

        let main_col = if self.status.is_empty() {
            column![content]
        } else {
            let banner = container(text(self.status.clone()).size(11).color(tokens.danger))
                .padding(Padding::from([6, 10]))
                .width(Length::Fill)
                .style(move |_| container::Style {
                    background: Some(Background::Color(Color {
                        a: 0.14,
                        ..tokens.danger
                    })),
                    border: Border {
                        color: tokens.danger,
                        width: 1.0,
                        radius: border::Radius::from(7.0),
                    },
                    ..container::Style::default()
                });
            column![banner, content].spacing(8)
        };

        let main_pane = container(main_col)
            .padding(12)
            .width(Length::Fill)
            .height(Length::Fill)
            .style(move |_| container::Style {
                background: Some(Background::Color(tokens.window_bg)),
                ..container::Style::default()
            });

        let workspace = row![self.sidebar(tokens), main_pane]
            .width(Length::Fill)
            .height(Length::Fill);

        // Right 3px resize edge strip + bottom 3px resize strip + bottom-right corner grip
        // so borderless enlarging (`> 820×560`) works cleanly on all platforms.
        let right_edge = mouse_area(
            container(hspace())
                .width(Length::Fixed(3.0))
                .height(Length::Fill),
        )
        .interaction(mouse::Interaction::ResizingHorizontally)
        .on_press(Message::ResizeWindow(window::Direction::East));

        let bottom_edge = mouse_area(
            container(hspace())
                .width(Length::Fill)
                .height(Length::Fixed(3.0)),
        )
        .interaction(mouse::Interaction::ResizingVertically)
        .on_press(Message::ResizeWindow(window::Direction::South));

        let corner_grip = mouse_area(
            container(hspace())
                .width(Length::Fixed(6.0))
                .height(Length::Fixed(6.0)),
        )
        .interaction(mouse::Interaction::ResizingDiagonallyDown)
        .on_press(Message::ResizeWindow(window::Direction::SouthEast));

        let middle = row![workspace, right_edge]
            .width(Length::Fill)
            .height(Length::Fill);
        let bottom = row![bottom_edge, corner_grip]
            .width(Length::Fill)
            .align_y(Alignment::End);

        container(
            column![self.titlebar(tokens), divider(tokens), middle, bottom]
                .width(Length::Fill)
                .height(Length::Fill),
        )
        .width(Length::Fill)
        .height(Length::Fill)
        .style(move |_| container::Style {
            background: Some(Background::Color(tokens.window_bg)),
            border: Border {
                color: tokens.border,
                width: 1.0,
                radius: border::Radius::from(0.0),
            },
            ..container::Style::default()
        })
        .into()
    }
}

fn labeled_slider<'a, M>(
    tokens: Tokens,
    label: &'a str,
    value_text: String,
    range: std::ops::RangeInclusive<u8>,
    value: u8,
    on_change: impl Fn(u8) -> M + 'a,
) -> Element<'a, M>
where
    M: Clone + 'a,
{
    column![
        row![
            text(label).size(12).color(tokens.text),
            hspace(),
            text(value_text)
                .size(12)
                .font(Font::MONOSPACE)
                .color(tokens.text_muted),
        ]
        .align_y(Alignment::Center),
        themed_slider(tokens, range, value, on_change),
    ]
    .spacing(3)
    .into()
}

fn tick_100ms_stream() -> impl iced::futures::Stream<Item = Message> {
    interval_stream(Duration::from_millis(100), Message::Tick)
}

fn state_500ms_stream() -> impl iced::futures::Stream<Item = Message> {
    interval_stream(Duration::from_millis(500), Message::PollState)
}

fn debug_400ms_stream() -> impl iced::futures::Stream<Item = Message> {
    interval_stream(Duration::from_millis(400), Message::PollDebug)
}

fn interval_stream(
    period: Duration,
    message: Message,
) -> impl iced::futures::Stream<Item = Message> {
    stream::channel(
        4,
        move |mut output: iced::futures::channel::mpsc::Sender<Message>| async move {
            loop {
                std::thread::sleep(period);
                if output.send(message.clone()).await.is_err() {
                    break;
                }
            }
        },
    )
}

fn short_model_name(name: &str) -> String {
    let stripped = name.strip_prefix("RAWM ").unwrap_or(name);
    stripped
        .strip_suffix(" (2.4G)")
        .unwrap_or(stripped)
        .to_owned()
}

fn parse_hex_rgb(raw: &str) -> Option<Rgb> {
    let hex = raw.trim().trim_start_matches('#');
    if hex.len() != 6 {
        return None;
    }
    let r = u8::from_str_radix(&hex[0..2], 16).ok()?;
    let g = u8::from_str_radix(&hex[2..4], 16).ok()?;
    let b = u8::from_str_radix(&hex[4..6], 16).ok()?;
    Some(Rgb::new(r, g, b))
}

fn macro_target_options() -> Vec<MacroTargetOption> {
    let mut out = vec![
        MacroTargetOption(MacroTarget::Mouse(MouseButton::Left)),
        MacroTargetOption(MacroTarget::Mouse(MouseButton::Right)),
        MacroTargetOption(MacroTarget::Mouse(MouseButton::Middle)),
        MacroTargetOption(MacroTarget::Mouse(MouseButton::Back)),
        MacroTargetOption(MacroTarget::Mouse(MouseButton::Forward)),
    ];
    for &usage in COMMON_HID_KEYS {
        out.push(MacroTargetOption(MacroTarget::Key(usage)));
    }
    out
}

fn iced_key_to_hid(key: &keyboard::Key) -> Option<u8> {
    use keyboard::key::Named;
    match key {
        keyboard::Key::Named(named) => match named {
            Named::Enter => Some(0x28),
            Named::Escape => Some(0x29),
            Named::Backspace => Some(0x2A),
            Named::Tab => Some(0x2B),
            Named::Space => Some(0x2C),
            Named::CapsLock => Some(0x39),
            Named::F1 => Some(0x3A),
            Named::F2 => Some(0x3B),
            Named::F3 => Some(0x3C),
            Named::F4 => Some(0x3D),
            Named::F5 => Some(0x3E),
            Named::F6 => Some(0x3F),
            Named::F7 => Some(0x40),
            Named::F8 => Some(0x41),
            Named::F9 => Some(0x42),
            Named::F10 => Some(0x43),
            Named::F11 => Some(0x44),
            Named::F12 => Some(0x45),
            Named::Insert => Some(0x49),
            Named::Home => Some(0x4A),
            Named::PageUp => Some(0x4B),
            Named::Delete => Some(0x4C),
            Named::End => Some(0x4D),
            Named::PageDown => Some(0x4E),
            Named::ArrowRight => Some(0x4F),
            Named::ArrowLeft => Some(0x50),
            Named::ArrowDown => Some(0x51),
            Named::ArrowUp => Some(0x52),
            Named::Control => Some(0xE0),
            Named::Shift => Some(0xE1),
            Named::Alt => Some(0xE2),
            Named::Super => Some(0xE3),
            _ => None,
        },
        keyboard::Key::Character(ch) => {
            let b = ch.as_bytes().first().copied()?;
            match b {
                b'a'..=b'z' => Some(0x04 + (b - b'a')),
                b'A'..=b'Z' => Some(0x04 + (b - b'A')),
                b'1'..=b'9' => Some(0x1E + (b - b'1')),
                b'0' => Some(0x27),
                b'-' | b'_' => Some(0x2D),
                b'=' | b'+' => Some(0x2E),
                b'[' | b'{' => Some(0x2F),
                b']' | b'}' => Some(0x30),
                b'\\' | b'|' => Some(0x31),
                b';' | b':' => Some(0x33),
                b'\'' | b'"' => Some(0x34),
                b'`' | b'~' => Some(0x35),
                b',' | b'<' => Some(0x36),
                b'.' | b'>' => Some(0x37),
                b'/' | b'?' => Some(0x38),
                _ => None,
            }
        }
        keyboard::Key::Unidentified => None,
    }
}

/// Runs the settings window.
///
/// # Errors
///
/// Returns [`crate::Error::Ui`] when the windowing backend fails.
pub fn run(mock: bool, debug: bool) -> crate::Result<()> {
    let icon = rawm_platform::app_icon_rgba()
        .and_then(|(rgba, w, h)| iced::window::icon::from_rgba(rgba, w, h).ok());
    iced::application(move || App::boot(mock, debug), App::update, App::view)
        .title("OpenRawmHub")
        .theme(App::theme)
        .subscription(App::subscription)
        .window(iced::window::Settings {
            size: iced::Size::new(820.0, 560.0),
            min_size: Some(iced::Size::new(820.0, 560.0)),
            decorations: false,
            icon,
            ..iced::window::Settings::default()
        })
        .centered()
        .run()
        .map_err(|error| crate::Error::Ui(error.to_string()))
}
