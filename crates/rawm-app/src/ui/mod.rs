//! The `iced` settings window.
//!
//! The window is deliberately compact (`760×560`), uses system fonts only and
//! renders through `tiny-skia`; no `wgpu` is linked. Closing the window ends the
//! process, returning all GUI memory to the OS while the daemon keeps running.

use std::fmt;

use iced::widget::{
    button, column, container, pick_list, row, scrollable, slider, text, text_input,
};
use iced::{
    Alignment, Background, Border, Color, Element, Length, Padding, Task, Theme, border, theme,
};
use rawm_profiles::{
    AppConfig, Language, Profile, Rule, RuleProfile, Theme as ThemeChoice, TriggerMode,
};
use rawm_protocol::buttons::{Action, MouseButton, MouseKeyMap};
use rawm_protocol::capability::Lod;

use crate::i18n::{Lang, translate};
use crate::ipc::{DaemonState, Request, Response, call};

fn hspace<'a>() -> Element<'a, Message> {
    iced::widget::Space::new().width(Length::Fill).into()
}

/// The visible tab.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Tab {
    /// DPI, polling rate and sensor toggles.
    Performance,
    /// Button remapping.
    Buttons,
    /// Lighting.
    Lighting,
    /// Profile management.
    Profiles,
    /// Application settings.
    Settings,
    /// Packet log.
    Debug,
}

impl Tab {
    const ALL: [Self; 6] = [
        Self::Performance,
        Self::Buttons,
        Self::Lighting,
        Self::Profiles,
        Self::Settings,
        Self::Debug,
    ];

    fn key(self) -> &'static str {
        match self {
            Self::Performance => "tab.performance",
            Self::Buttons => "tab.buttons",
            Self::Lighting => "tab.lighting",
            Self::Profiles => "tab.profiles",
            Self::Settings => "tab.settings",
            Self::Debug => "tab.debug",
        }
    }
}

/// A theme choice that can be rendered by `pick_list`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ThemeOption(pub ThemeChoice);

impl fmt::Display for ThemeOption {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        let text = match self.0 {
            ThemeChoice::System => "System",
            ThemeChoice::Light => "Light",
            ThemeChoice::Dark => "Dark",
        };
        formatter.write_str(text)
    }
}

/// A language choice that can be rendered by `pick_list`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct LangOption(pub Language);

impl fmt::Display for LangOption {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        let text = match self.0 {
            Language::System => "System",
            Language::En => "English",
            Language::Ru => "Русский",
        };
        formatter.write_str(text)
    }
}

/// A lift-off distance choice that can be rendered by `pick_list`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct LodOption(pub Lod);

impl fmt::Display for LodOption {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        let text = match self.0 {
            Lod::Low => "Low",
            Lod::Medium => "Medium",
            Lod::High => "High",
        };
        formatter.write_str(text)
    }
}

/// A button action choice that can be rendered by `pick_list`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ActionOption(pub Action);

impl fmt::Display for ActionOption {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        let text = match self.0 {
            Action::Disabled => "Disabled",
            Action::Mouse(MouseButton::Left) => "Left click",
            Action::Mouse(MouseButton::Right) => "Right click",
            Action::Mouse(MouseButton::Middle) => "Middle click",
            Action::Mouse(MouseButton::Back) => "Back",
            Action::Mouse(MouseButton::Forward) => "Forward",
            Action::Scroll(_) => "Scroll",
            Action::DpiUp => "DPI +",
            Action::DpiDown => "DPI −",
            Action::DpiCycle => "DPI cycle",
            Action::ProfileNext => "Next profile",
            Action::ProfilePrev => "Previous profile",
            Action::OnboardSlot { .. } => "Onboard slot",
            Action::Media(_) => "Media",
            Action::Key(_) => "Key combination",
        };
        formatter.write_str(text)
    }
}

/// A connected device, rendered by the device picker.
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

/// A trigger mode choice that can be rendered by `pick_list`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct TriggerOption(pub TriggerMode);

impl fmt::Display for TriggerOption {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        let text = match self.0 {
            TriggerMode::WhileProcessRunning => "While running",
            TriggerMode::FocusBased => "On focus",
        };
        formatter.write_str(text)
    }
}

/// A profile choice that can be rendered by `pick_list`.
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
    /// A tab was selected.
    Tab(Tab),
    /// A device was selected.
    Device(usize),
    /// Reload the daemon state.
    Refresh,
    /// The X DPI slider moved.
    DpiX(u16),
    /// The Y DPI slider moved.
    DpiY(u16),
    /// The DPI change was committed.
    DpiCommit,
    /// The polling rate was selected.
    Polling(u16),
    /// The lift-off distance was selected.
    Lod(LodOption),
    /// Motion Sync was toggled.
    MotionSync(bool),
    /// Ripple Control was toggled.
    Ripple(bool),
    /// Angle Snapping was toggled.
    AngleSnap(bool),
    /// Glass Mode was toggled.
    Glass(bool),
    /// The angle tuning slider moved.
    AngleTuning(u8),
    /// The sleep timer slider moved.
    SleepTime(u16),
    /// The key delay slider moved.
    KeyDelay(u8),
    /// The brightness slider moved.
    Brightness(u8),
    /// The lighting mode was selected.
    LightMode(u8),
    /// The colour text field changed.
    ColorHex(String),
    /// The new profile name changed.
    ProfileName(String),
    /// A profile was applied.
    ApplyProfile(String),
    /// A profile was deleted.
    DeleteProfile(String),
    /// The current state was saved as a profile.
    SaveProfile,
    /// The configuration was written to onboard flash.
    SaveOnboard,
    /// The device was factory-restored.
    Restore,
    /// The device was rebooted.
    Reboot,
    /// The theme was changed.
    Theme(ThemeOption),
    /// The language was changed.
    Language(LangOption),
    /// Launch-at-startup was toggled.
    Autostart(bool),
    /// Start-minimized was toggled.
    StartMinimized(bool),
    /// Notifications were toggled.
    Notifications(bool),
    /// Auto-profiles were paused or resumed.
    Pause(bool),
    /// The auto-profile master switch was toggled.
    AutoProfiles(bool),
    /// The default profile was selected.
    DefaultProfile(ProfileOption),
    /// The new rule name changed.
    RuleName(String),
    /// The new rule application changed.
    RuleExe(String),
    /// The new rule trigger changed.
    RuleTrigger(TriggerOption),
    /// The new rule profile changed.
    RuleProfile(ProfileOption),
    /// A rule was added.
    AddRule,
    /// A rule was deleted.
    DeleteRule(String),
    /// A rule was enabled or disabled.
    ToggleRule(String),
}

/// The application state.
pub struct App {
    lang: Lang,
    theme_choice: ThemeChoice,
    accent: Color,
    tab: Tab,
    state: DaemonState,
    profiles: Vec<Profile>,
    config: AppConfig,
    selected: usize,
    status: String,
    debug: Vec<String>,
    dpi_x: u16,
    dpi_y: u16,
    polling: u16,
    lod: Lod,
    motion_sync: bool,
    ripple: bool,
    angle_snap: bool,
    glass: bool,
    angle_tuning: u8,
    sleep_time: u16,
    key_delay: u8,
    buttons: MouseKeyMap,
    brightness: u8,
    light_mode: u8,
    color_hex: String,
    profile_name: String,
    rule_name: String,
    rule_exe: String,
    rule_trigger: TriggerMode,
    rule_profile: Option<String>,
    mock: bool,
}

impl App {
    /// Creates the window state and loads the daemon snapshot.
    #[must_use]
    pub fn new(mock: bool, debug: bool) -> Self {
        let mut app = Self {
            lang: Lang::system(),
            theme_choice: ThemeChoice::System,
            accent: Color::from_rgb(0.12, 0.56, 1.0),
            tab: Tab::Performance,
            state: DaemonState::default(),
            profiles: Vec::new(),
            config: AppConfig::default(),
            selected: 0,
            status: String::new(),
            debug: Vec::new(),
            dpi_x: 800,
            dpi_y: 800,
            polling: 1000,
            lod: Lod::Low,
            motion_sync: true,
            ripple: true,
            angle_snap: false,
            glass: false,
            angle_tuning: 0,
            sleep_time: 300,
            key_delay: 4,
            buttons: MouseKeyMap::default(),
            brightness: 80,
            light_mode: 1,
            color_hex: "#1E90FF".to_owned(),
            profile_name: String::new(),
            rule_name: String::new(),
            rule_exe: String::new(),
            rule_trigger: TriggerMode::WhileProcessRunning,
            rule_profile: None,
            mock,
        };
        if debug {
            app.debug.push("debug logging enabled".to_owned());
        }
        // The window can open before the daemon has finished scanning HID
        // interfaces, so retry instead of showing "daemon is not running".
        for attempt in 0..8 {
            app.reload();
            if app.state.running && !app.state.devices.is_empty() {
                break;
            }
            if attempt < 7 {
                std::thread::sleep(std::time::Duration::from_millis(250));
            }
        }
        app
    }

    fn t(&self, key: &str) -> &'static str {
        translate(self.lang, key)
    }

    fn reload(&mut self) {
        match call(&Request::GetState) {
            Ok(Response::State(state)) => {
                self.state = *state;
                self.status.clear();
                self.sync_from_device();
            }
            Ok(Response::Error { message }) => self.status = message,
            Ok(_) => {}
            Err(error) => self.status = format!("{}: {error}", self.t("error.daemon")),
        }
        if let Ok(Response::Profiles(profiles)) = call(&Request::ListProfiles) {
            self.profiles = profiles;
        }
    }

    fn sync_from_device(&mut self) {
        let Some(device) = self.state.devices.get(self.selected) else {
            return;
        };
        self.dpi_x = device.dpi_x;
        self.dpi_y = device.dpi_y;
        self.polling = device.polling_rate;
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
            Ok(_) => self.status = self.t("status.saved").to_owned(),
            Err(error) => self.status = error.to_string(),
        }
        self.reload();
    }

    fn update(&mut self, message: Message) -> Task<Message> {
        match message {
            Message::Tab(tab) => {
                self.tab = tab;
                self.reload();
            }
            Message::Device(index) => {
                self.selected = index;
                self.sync_from_device();
            }
            Message::Refresh => self.reload(),
            Message::DpiX(value) => self.dpi_x = value,
            Message::DpiY(value) => self.dpi_y = value,
            Message::DpiCommit => {
                if let Some(device) = self.device_id() {
                    self.send(Request::SetDpi {
                        device,
                        dpi_x: self.dpi_x,
                        dpi_y: self.dpi_y,
                    });
                }
            }
            Message::Polling(rate) => {
                self.polling = rate;
                if let Some(device) = self.device_id() {
                    self.send(Request::SetPollingRate { device, rate });
                }
            }
            Message::Lod(option) => self.lod = option.0,
            Message::MotionSync(value) => self.motion_sync = value,
            Message::Ripple(value) => self.ripple = value,
            Message::AngleSnap(value) => self.angle_snap = value,
            Message::Glass(value) => self.glass = value,
            Message::AngleTuning(value) => self.angle_tuning = value,
            Message::SleepTime(value) => self.sleep_time = value,
            Message::KeyDelay(value) => self.key_delay = value,
            Message::Brightness(value) => self.brightness = value,
            Message::LightMode(value) => self.light_mode = value,
            Message::ColorHex(value) => self.color_hex = value,
            Message::ProfileName(value) => self.profile_name = value,
            Message::ApplyProfile(id) => self.send(Request::ApplyProfile { id }),
            Message::DeleteProfile(id) => self.send(Request::DeleteProfile { id }),
            Message::SaveProfile => {
                let name = if self.profile_name.trim().is_empty() {
                    "Profile".to_owned()
                } else {
                    self.profile_name.trim().to_owned()
                };
                let Some(device) = self.state.devices.get(self.selected) else {
                    return Task::none();
                };
                let mut profile = Profile::new(
                    rawm_profiles::model::slugify(&name),
                    name,
                    device.model_id.clone(),
                );
                let param = rawm_protocol::mouse::MouseParam {
                    cpi_x: self.dpi_x,
                    cpi_y: self.dpi_y,
                    polling_rate: self.polling,
                    lod: self.lod.as_u8(),
                    motion_sync: self.motion_sync,
                    ripple_control: self.ripple,
                    angle_snapping: self.angle_snap,
                    glass_mode: self.glass,
                    angle_tuning: self.angle_tuning,
                    ..rawm_protocol::mouse::MouseParam::default()
                };
                profile.mouse = Some(param);
                profile.buttons = Some(self.buttons);
                self.send(Request::SaveProfile {
                    profile: Box::new(profile),
                });
                self.profile_name.clear();
            }
            Message::SaveOnboard => {
                if let Some(device) = self.device_id() {
                    self.send(Request::SaveToOnboard { device });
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
            Message::Theme(option) => {
                self.theme_choice = option.0;
                self.config.theme = option.0;
                self.persist();
            }
            Message::Language(option) => {
                self.config.language = option.0;
                self.lang = Lang::resolve(option.0);
                self.persist();
            }
            Message::Autostart(value) => {
                self.config.launch_at_startup = value;
                if let Err(error) = rawm_platform::autostart::set_enabled(value) {
                    self.status = error.to_string();
                }
                self.persist();
            }
            Message::StartMinimized(value) => {
                self.config.start_minimized = value;
                self.persist();
            }
            Message::Notifications(value) => {
                self.config.notifications = value;
                self.persist();
            }
            Message::Pause(value) => {
                self.config.auto_profiles_paused = value;
                self.persist();
            }
            Message::AutoProfiles(value) => {
                self.config.auto_profiles_enabled = value;
                self.persist();
            }
            Message::DefaultProfile(option) => {
                self.config.auto_profiles_default = option.id;
                self.persist();
            }
            Message::RuleName(value) => self.rule_name = value,
            Message::RuleExe(value) => self.rule_exe = value,
            Message::RuleTrigger(option) => self.rule_trigger = option.0,
            Message::RuleProfile(option) => self.rule_profile = option.id,
            Message::AddRule => self.add_rule(),
            Message::DeleteRule(id) => {
                self.config.rules.retain(|rule| rule.id != id);
                self.persist();
            }
            Message::ToggleRule(id) => {
                if let Some(rule) = self.config.rules.iter_mut().find(|rule| rule.id == id) {
                    rule.enabled = !rule.enabled;
                }
                self.persist();
            }
        }
        Task::none()
    }

    fn add_rule(&mut self) {
        let exe = self.rule_exe.trim().to_owned();
        if exe.is_empty() {
            self.status = "application is required".to_owned();
            return;
        }
        let name = if self.rule_name.trim().is_empty() {
            exe.clone()
        } else {
            self.rule_name.trim().to_owned()
        };
        let profile_id = self
            .rule_profile
            .clone()
            .or_else(|| self.profiles.first().map(|profile| profile.id.clone()));
        let mut bindings = Vec::new();
        if let Some(profile_id) = profile_id {
            let model_id = self
                .profiles
                .iter()
                .find(|profile| profile.id == profile_id)
                .map(|profile| profile.model_id.clone())
                .unwrap_or_default();
            bindings.push(RuleProfile {
                model_id,
                profile_id,
            });
        }
        self.config.rules.push(Rule::new(
            name,
            exe,
            self.rule_trigger,
            bindings.into_iter().next(),
        ));
        self.rule_name.clear();
        self.rule_exe.clear();
        self.persist();
    }

    fn persist(&mut self) {
        let config = self.config.clone();
        self.send(Request::SetConfig {
            config: Box::new(config),
        });
    }

    fn theme(&self) -> Theme {
        let dark = match self.theme_choice {
            ThemeChoice::Light => false,
            ThemeChoice::Dark => true,
            ThemeChoice::System => true,
        };
        let palette = if dark {
            theme::Palette {
                background: Color::from_rgb(0.07, 0.08, 0.10),
                text: Color::from_rgb(0.92, 0.93, 0.95),
                primary: self.accent,
                warning: Color::from_rgb(0.95, 0.65, 0.20),
                success: Color::from_rgb(0.20, 0.80, 0.45),
                danger: Color::from_rgb(0.90, 0.32, 0.32),
            }
        } else {
            theme::Palette {
                background: Color::from_rgb(0.96, 0.97, 0.99),
                text: Color::from_rgb(0.10, 0.11, 0.13),
                primary: self.accent,
                warning: Color::from_rgb(0.95, 0.65, 0.20),
                success: Color::from_rgb(0.10, 0.60, 0.30),
                danger: Color::from_rgb(0.80, 0.20, 0.20),
            }
        };
        Theme::custom("OpenRawmHub".to_owned(), palette)
    }

    fn header(&self) -> Element<'_, Message> {
        let refresh = button(text(self.t("label.refresh")).size(12))
            .on_press(Message::Refresh)
            .padding(Padding::from([5, 10]));

        // The tabs live in the title bar: the old title block wasted a third of
        // the window height and pushed the content below the fold. The device
        // picker moved to the footer so this row cannot overflow.
        row![self.tabs(), hspace(), refresh]
            .spacing(10)
            .align_y(Alignment::Center)
            .into()
    }

    fn tabs(&self) -> Element<'_, Message> {
        let mut bar = row![].spacing(6);
        for tab in Tab::ALL {
            let selected = tab == self.tab;
            let label = text(self.t(tab.key())).size(13);
            let button = button(label)
                .on_press(Message::Tab(tab))
                .padding(Padding::from([6, 14]))
                .style(move |theme, status| tab_style(theme, status, selected));
            bar = bar.push(button);
        }
        bar.into()
    }

    fn performance(&self) -> Element<'_, Message> {
        let dpi = card(
            self.t("label.dpi_x"),
            column![
                row![
                    text(format!("{}", self.dpi_x)).size(13),
                    hspace(),
                    button(text(self.t("label.apply")).size(12))
                        .on_press(Message::DpiCommit)
                        .padding(Padding::from([4, 10])),
                ]
                .align_y(Alignment::Center),
                slider(50..=26_000, self.dpi_x, Message::DpiX),
                text(self.t("label.dpi_y")).size(12),
                slider(50..=26_000, self.dpi_y, Message::DpiY),
            ]
            .spacing(8),
        );

        let polling = card(
            self.t("label.polling"),
            pick_list(
                vec![125u16, 250, 500, 1000],
                Some(self.polling),
                Message::Polling,
            ),
        );

        let lod = card(
            self.t("label.lod"),
            pick_list(
                vec![
                    LodOption(Lod::Low),
                    LodOption(Lod::Medium),
                    LodOption(Lod::High),
                ],
                Some(LodOption(self.lod)),
                Message::Lod,
            ),
        );

        let toggles = card(
            self.t("label.motion_sync"),
            column![
                toggle_row(
                    self.t("label.motion_sync"),
                    self.motion_sync,
                    Message::MotionSync(!self.motion_sync)
                ),
                toggle_row(
                    self.t("label.ripple"),
                    self.ripple,
                    Message::Ripple(!self.ripple)
                ),
                toggle_row(
                    self.t("label.angle_snap"),
                    self.angle_snap,
                    Message::AngleSnap(!self.angle_snap)
                ),
                toggle_row(
                    self.t("label.glass"),
                    self.glass,
                    Message::Glass(!self.glass)
                ),
            ]
            .spacing(10),
        );

        let tuning = card(
            self.t("label.angle_tuning"),
            column![
                slider(0..=100, self.angle_tuning, Message::AngleTuning),
                text(self.t("label.sleep")).size(12),
                slider(0..=900, self.sleep_time, Message::SleepTime),
                text(self.t("label.key_delay")).size(12),
                slider(0..=20, self.key_delay, Message::KeyDelay),
            ]
            .spacing(8),
        );

        // A single column: a two-column row made the content wider than the
        // window, which then pushed the header and the right column off-screen.
        column![dpi, polling, lod, toggles, tuning]
            .spacing(12)
            .width(Length::Fill)
            .into()
    }

    fn buttons_tab(&self) -> Element<'_, Message> {
        let mut list = column![].spacing(8);
        for (index, action) in self.buttons.buttons.iter().enumerate() {
            let label = format!("M{}", index + 1);
            list = list.push(
                row![
                    text(label).size(13).width(Length::Fixed(40.0)),
                    text(ActionOption(*action).to_string()).size(12),
                ]
                .spacing(12)
                .align_y(Alignment::Center),
            );
        }
        column![
            card(self.t("label.buttons"), list),
            card(
                self.t("label.coming_v1_1"),
                text(self.t("label.buttons_readonly")).size(12),
            ),
        ]
        .spacing(12)
        .into()
    }

    fn lighting(&self) -> Element<'_, Message> {
        card(
            self.t("label.lighting"),
            column![
                text(self.t("label.mode")).size(12),
                pick_list(
                    vec![0u8, 1, 2, 3],
                    Some(self.light_mode),
                    Message::LightMode
                ),
                text(self.t("label.color")).size(12),
                text_input("#1E90FF", &self.color_hex).on_input(Message::ColorHex),
                text(self.t("label.brightness")).size(12),
                slider(0..=100, self.brightness, Message::Brightness),
            ]
            .spacing(8),
        )
    }

    fn profiles(&self) -> Element<'_, Message> {
        let mut list = column![].spacing(8);
        if self.profiles.is_empty() {
            list = list.push(text(self.t("label.none")).size(12));
        }
        for profile in &self.profiles {
            let id = profile.id.clone();
            let delete_id = profile.id.clone();
            list = list.push(
                row![
                    text(profile.name.clone()).size(13),
                    hspace(),
                    button(text(self.t("label.apply")).size(12))
                        .on_press(Message::ApplyProfile(id))
                        .padding(Padding::from([4, 10])),
                    button(text(self.t("label.delete")).size(12))
                        .on_press(Message::DeleteProfile(delete_id))
                        .padding(Padding::from([4, 10])),
                ]
                .spacing(8)
                .align_y(Alignment::Center),
            );
        }

        let save = row![
            text_input(self.t("label.name"), &self.profile_name).on_input(Message::ProfileName),
            button(text(self.t("label.save_current")).size(12))
                .on_press(Message::SaveProfile)
                .padding(Padding::from([6, 12])),
        ]
        .spacing(8)
        .align_y(Alignment::Center);

        let maintenance = row![
            button(text(self.t("label.save_onboard")).size(12))
                .on_press(Message::SaveOnboard)
                .padding(Padding::from([6, 12])),
            button(text(self.t("label.restore")).size(12))
                .on_press(Message::Restore)
                .padding(Padding::from([6, 12])),
            button(text(self.t("label.reboot")).size(12))
                .on_press(Message::Reboot)
                .padding(Padding::from([6, 12])),
        ]
        .spacing(8);

        column![
            card(self.t("label.profiles"), list),
            card(self.t("label.save_current"), save),
            card(self.t("label.save_onboard"), maintenance),
        ]
        .spacing(12)
        .into()
    }

    fn settings(&self) -> Element<'_, Message> {
        let theme_picker = card(
            self.t("label.theme"),
            pick_list(
                vec![
                    ThemeOption(ThemeChoice::System),
                    ThemeOption(ThemeChoice::Light),
                    ThemeOption(ThemeChoice::Dark),
                ],
                Some(ThemeOption(self.theme_choice)),
                Message::Theme,
            ),
        );

        let language = card(
            self.t("label.language"),
            pick_list(
                vec![
                    LangOption(Language::System),
                    LangOption(Language::En),
                    LangOption(Language::Ru),
                ],
                Some(LangOption(self.config.language)),
                Message::Language,
            ),
        );

        let behaviour = card(
            self.t("label.settings"),
            column![
                toggle_row(
                    self.t("label.autostart"),
                    self.config.launch_at_startup,
                    Message::Autostart(!self.config.launch_at_startup)
                ),
                toggle_row(
                    self.t("label.start_minimized"),
                    self.config.start_minimized,
                    Message::StartMinimized(!self.config.start_minimized)
                ),
                toggle_row(
                    self.t("label.notifications"),
                    self.config.notifications,
                    Message::Notifications(!self.config.notifications)
                ),
                toggle_row(
                    self.t("label.pause"),
                    self.config.auto_profiles_paused,
                    Message::Pause(!self.config.auto_profiles_paused)
                ),
            ]
            .spacing(10),
        );

        column![theme_picker, language, behaviour, self.auto_profiles_card()]
            .spacing(12)
            .into()
    }

    fn profile_options(&self, include_none: bool) -> Vec<ProfileOption> {
        let mut options = Vec::new();
        if include_none {
            options.push(ProfileOption {
                id: None,
                label: self.t("label.none").to_owned(),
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

    fn auto_profiles_card(&self) -> Element<'_, Message> {
        let default_options = self.profile_options(true);
        let default_selected = default_options
            .iter()
            .find(|option| option.id == self.config.auto_profiles_default)
            .cloned();

        let mut rules = column![].spacing(8);
        if self.config.rules.is_empty() {
            rules = rules.push(text(self.t("label.no_rules")).size(12));
        }
        for rule in &self.config.rules {
            let delete_id = rule.id.clone();
            let toggle_id = rule.id.clone();
            rules = rules.push(
                row![
                    text(rule.name.clone()).size(13),
                    text(rule.app.exe.clone()).size(11),
                    hspace(),
                    button(text(if rule.enabled { "On" } else { "Off" }).size(11))
                        .on_press(Message::ToggleRule(toggle_id))
                        .padding(Padding::from([4, 10])),
                    button(text(self.t("label.delete")).size(11))
                        .on_press(Message::DeleteRule(delete_id))
                        .padding(Padding::from([4, 10])),
                ]
                .spacing(8)
                .align_y(Alignment::Center),
            );
        }

        let rule_options = self.profile_options(false);
        let rule_selected = rule_options
            .iter()
            .find(|option| option.id == self.rule_profile)
            .cloned();

        let form = column![
            text_input(self.t("label.rule_name"), &self.rule_name).on_input(Message::RuleName),
            text_input(self.t("label.rule_exe"), &self.rule_exe).on_input(Message::RuleExe),
            row![
                pick_list(
                    vec![
                        TriggerOption(TriggerMode::WhileProcessRunning),
                        TriggerOption(TriggerMode::FocusBased),
                    ],
                    Some(TriggerOption(self.rule_trigger)),
                    Message::RuleTrigger,
                ),
                pick_list(rule_options, rule_selected, Message::RuleProfile),
                button(text(self.t("label.add_rule")).size(12))
                    .on_press(Message::AddRule)
                    .padding(Padding::from([6, 12])),
            ]
            .spacing(8)
            .align_y(Alignment::Center),
        ]
        .spacing(8);

        card(
            self.t("label.auto_profiles"),
            column![
                toggle_row(
                    self.t("label.auto_profiles"),
                    self.config.auto_profiles_enabled,
                    Message::AutoProfiles(!self.config.auto_profiles_enabled)
                ),
                text(self.t("label.default_profile")).size(12),
                pick_list(default_options, default_selected, Message::DefaultProfile),
                text(self.t("label.rules")).size(12),
                rules,
                form,
            ]
            .spacing(10),
        )
    }

    fn debug_tab(&self) -> Element<'_, Message> {
        let mut log = column![].spacing(4);
        if self.debug.is_empty() {
            log = log.push(text(self.t("debug.empty")).size(12));
        }
        for line in &self.debug {
            log = log.push(text(line.clone()).size(11));
        }
        card(self.t("debug.title"), log)
    }

    fn view(&self) -> Element<'_, Message> {
        let content: Element<'_, Message> = match self.tab {
            Tab::Performance => self.performance(),
            Tab::Buttons => self.buttons_tab(),
            Tab::Lighting => self.lighting(),
            Tab::Profiles => self.profiles(),
            Tab::Settings => self.settings(),
            Tab::Debug => self.debug_tab(),
        };

        // The right-hand label is derived from the daemon state, never assumed:
        // it used to say "Connected" while the left-hand message said the
        // daemon was not running.
        let connection = if self.mock {
            self.t("status.mock").to_owned()
        } else if !self.state.running {
            self.t("status.disconnected").to_owned()
        } else if self.state.devices.is_empty() {
            self.t("device.none").to_owned()
        } else {
            format!(
                "{} · {}",
                self.t("status.connected"),
                self.state.devices.len()
            )
        };

        let device = self.state.devices.get(self.selected);
        let battery = device
            .and_then(|device| device.battery_percent)
            .map(|percent| format!("{percent}%"))
            .unwrap_or_else(|| "—".to_owned());
        let firmware = device
            .and_then(|device| device.firmware.clone())
            .unwrap_or_else(|| "—".to_owned());
        let info = if self.status.is_empty() {
            format!("{battery} · FW {firmware}")
        } else {
            self.status.clone()
        };

        let picker: Element<'_, Message> = if self.state.devices.len() > 1 {
            let options: Vec<DeviceOption> = self
                .state
                .devices
                .iter()
                .enumerate()
                .map(|(index, device)| DeviceOption {
                    index,
                    label: device.model_name.clone(),
                })
                .collect();
            let selected = options.get(self.selected).cloned();
            pick_list(options, selected, |option: DeviceOption| {
                Message::Device(option.index)
            })
            .text_size(11)
            .into()
        } else {
            hspace()
        };

        let footer = row![
            picker,
            text(info).size(11),
            hspace(),
            text(connection).size(11),
        ]
        .spacing(10)
        .align_y(Alignment::Center);

        column![
            self.header(),
            scrollable(content).width(Length::Fill).height(Length::Fill),
            footer,
        ]
        .spacing(10)
        .padding(12)
        .width(Length::Fill)
        .height(Length::Fill)
        .into()
    }
}

fn card<'a>(title: &'a str, body: impl Into<Element<'a, Message>>) -> Element<'a, Message> {
    container(column![text(title).size(13), body.into()].spacing(10))
        .padding(14)
        .width(Length::Fill)
        .style(card_style)
        .into()
}

fn toggle_row<'a>(label: &'a str, is_on: bool, message: Message) -> Element<'a, Message> {
    row![text(label).size(12), hspace(), pill_toggle(is_on, message),]
        .align_y(Alignment::Center)
        .into()
}

fn pill_toggle<'a>(is_on: bool, message: Message) -> Element<'a, Message> {
    let knob = container(text(""))
        .width(Length::Fixed(16.0))
        .height(Length::Fixed(16.0))
        .style(knob_style);
    let content: Element<'a, Message> = if is_on {
        row![hspace(), knob].into()
    } else {
        row![knob, hspace()].into()
    };
    button(
        container(content)
            .width(Length::Fixed(40.0))
            .height(Length::Fixed(22.0))
            .padding(3)
            .style(move |theme| track_style(theme, is_on)),
    )
    .on_press(message)
    .padding(0)
    .style(|_theme, _status| button::Style {
        background: None,
        ..button::Style::default()
    })
    .into()
}

fn card_style(theme: &Theme) -> container::Style {
    let palette = theme.extended_palette();
    container::Style {
        background: Some(Background::Color(palette.background.weak.color)),
        border: Border {
            color: palette.background.strong.color,
            width: 1.0,
            radius: border::Radius::from(12.0),
        },
        ..container::Style::default()
    }
}

fn knob_style(_theme: &Theme) -> container::Style {
    container::Style {
        background: Some(Background::Color(Color::WHITE)),
        border: Border {
            color: Color::TRANSPARENT,
            width: 0.0,
            radius: border::Radius::from(8.0),
        },
        ..container::Style::default()
    }
}

fn track_style(theme: &Theme, is_on: bool) -> container::Style {
    let palette = theme.extended_palette();
    let color = if is_on {
        palette.primary.strong.color
    } else {
        palette.background.strong.color
    };
    container::Style {
        background: Some(Background::Color(color)),
        border: Border {
            color: Color::TRANSPARENT,
            width: 0.0,
            radius: border::Radius::from(11.0),
        },
        ..container::Style::default()
    }
}

fn tab_style(theme: &Theme, status: button::Status, selected: bool) -> button::Style {
    let palette = theme.extended_palette();
    let background = if selected {
        Some(Background::Color(palette.primary.strong.color))
    } else if matches!(status, button::Status::Hovered) {
        Some(Background::Color(palette.background.strong.color))
    } else {
        None
    };
    button::Style {
        background,
        text_color: if selected {
            palette.primary.strong.text
        } else {
            palette.background.base.text
        },
        border: Border {
            color: Color::TRANSPARENT,
            width: 0.0,
            radius: border::Radius::from(10.0),
        },
        ..button::Style::default()
    }
}

/// Runs the settings window.
///
/// # Errors
///
/// Returns [`crate::Error::Ui`] when the windowing backend fails.
pub fn run(mock: bool, debug: bool) -> crate::Result<()> {
    iced::application(move || App::new(mock, debug), App::update, App::view)
        .title("OpenRawmHub")
        .theme(App::theme)
        .window_size((900.0, 640.0))
        .centered()
        .run()
        .map_err(|error| crate::Error::Ui(error.to_string()))
}
