//! The background service: tray, HID sessions, IPC and the auto-profile engine.

use std::collections::VecDeque;
use std::process::Child;
use std::sync::mpsc::{Receiver, RecvTimeoutError, Sender, channel};
use std::time::{Duration, Instant};

use rawm_hid::{HidApiTransport, HidTransport, HotplugEvent, HotplugWatcher, MockTransport};
use rawm_platform::{
    AppPaths, InstanceLock, Tray, TrayCommand, TrayState, WatchEvent, Watcher,
    close_existing_window, focus_existing_window,
};
use rawm_profiles::{
    AppConfig, DebugMode, Engine, EngineInput, Lighting, Profile, ProfileStore, SwitchDecision,
};
use rawm_protocol::buttons::MouseKeyMap;
use rawm_protocol::device::{Transport, same_hardware_model};
use rawm_protocol::mouse::MouseParam;

use crate::cli::Args;
use crate::device::{DeviceSession, FLASH_DEBOUNCE};
use crate::error::{Error, Result};
use crate::ipc::{DaemonState, PacketDirection, PacketLogEntry, Request, Response, Server, Stream};

/// How often the daemon wakes up to service the Win32 message queue / devices.
#[cfg(windows)]
const TICK: Duration = Duration::from_millis(50);
#[cfg(not(windows))]
const TICK: Duration = Duration::from_millis(250);

/// Name of the single-instance lock.
const LOCK_NAME: &str = "openrawmhub-daemon";

/// Maximum packet/diagnostic entries kept in RAM for the Debug tab.
const MAX_PACKET_LOG: usize = 500;

struct DeviceBaseline {
    device_id: String,
    model_id: String,
    param: MouseParam,
    keys: MouseKeyMap,
    lighting: Lighting,
    sleep_time: u16,
}

enum DaemonEvent {
    Ipc(Request, Sender<Response>),
}

/// The running daemon.
pub struct Daemon {
    args: Args,
    store: ProfileStore,
    config: AppConfig,
    engine: Engine,
    transport: Box<dyn HidTransport>,
    sessions: Vec<DeviceSession>,
    pre_rule_baselines: Vec<DeviceBaseline>,
    profiles_cache: Vec<(String, String)>,
    packet_log: VecDeque<PacketLogEntry>,
    tray: Option<Tray>,
    watcher: Option<Watcher>,
    hotplug: Option<HotplugWatcher>,
    ui_child: Option<Child>,
    events_tx: Sender<DaemonEvent>,
    events_rx: Receiver<DaemonEvent>,
    state: DaemonState,
    shutdown: bool,
}

impl Daemon {
    /// Prepares the daemon.
    ///
    /// # Errors
    ///
    /// Returns an error when the application directory, the profile store or
    /// the HID backend cannot be initialised.
    pub fn new(args: Args) -> Result<Self> {
        let paths = AppPaths::discover()?;
        paths.ensure()?;
        let store = ProfileStore::new(paths.root());
        store.ensure_dirs()?;
        let config = store.load_config()?;
        sync_log_level(&config, args.debug);
        let engine = Engine::new(config.clone());
        let transport: Box<dyn HidTransport> = if args.mock {
            Box::new(MockTransport::with_default_devices())
        } else {
            Box::new(HidApiTransport::new()?)
        };
        let (events_tx, events_rx) = channel();
        Ok(Self {
            args,
            store,
            config,
            engine,
            transport,
            sessions: Vec::new(),
            pre_rule_baselines: Vec::new(),
            profiles_cache: Vec::new(),
            packet_log: VecDeque::with_capacity(MAX_PACKET_LOG),
            tray: None,
            watcher: None,
            hotplug: None,
            ui_child: None,
            events_tx,
            events_rx,
            state: DaemonState {
                mock: args.mock,
                build_id: env!("OPENRAWMHUB_BUILD_ID").to_owned(),
                ..DaemonState::default()
            },
            shutdown: false,
        })
    }

    /// Runs the daemon until it is asked to stop.
    ///
    /// # Errors
    ///
    /// Returns an error when the IPC endpoint cannot be bound.
    pub fn run(mut self) -> Result<()> {
        let Some(_lock) = InstanceLock::acquire(LOCK_NAME)? else {
            log::info!("another daemon instance is already running");
            return Ok(());
        };

        // Bind the IPC endpoint before scanning devices: the launcher and the
        // UI poll it, and a slow HID scan must not look like a dead daemon.
        self.start_ipc()?;
        self.tray = match Tray::new() {
            Ok(tray) => Some(tray),
            Err(error) => {
                log::warn!("system tray unavailable: {error}");
                None
            }
        };
        self.refresh_profiles_cache();
        self.scan_devices();
        self.apply_default_profile_if_idle();
        self.drain_packet_logs();
        self.start_hotplug();
        self.restart_watcher();
        self.refresh_state();

        log::info!(
            "daemon started (mock={}, devices={})",
            self.args.mock,
            self.sessions.len()
        );

        while !self.shutdown {
            match self.events_rx.recv_timeout(TICK) {
                Ok(event) => self.handle(event),
                Err(RecvTimeoutError::Timeout) => {}
                Err(RecvTimeoutError::Disconnected) => break,
            }
            self.tick();
        }

        // Briefly notify any connected UI over IPC before tearing down.
        let shutdown_deadline = Instant::now() + Duration::from_millis(250);
        while Instant::now() < shutdown_deadline {
            let ui_exited = self
                .ui_child
                .as_mut()
                .is_none_or(|c| !matches!(c.try_wait(), Ok(None)));
            if ui_exited {
                break;
            }
            if let Ok(event) = self.events_rx.recv_timeout(Duration::from_millis(25)) {
                self.handle(event);
            }
        }
        if let Some(child) = &mut self.ui_child
            && matches!(child.try_wait(), Ok(None))
        {
            let _ = child.kill();
        }

        log::info!("daemon stopped");
        Ok(())
    }

    fn start_ipc(&mut self) -> Result<()> {
        let endpoint = crate::ipc::endpoint()?;
        let sender = self.events_tx.clone();
        std::thread::Builder::new()
            .name("rawm-ipc".to_owned())
            .spawn(move || serve(endpoint, sender))
            .map_err(|error| Error::Ipc(error.to_string()))?;
        Ok(())
    }

    fn start_hotplug(&mut self) {
        match HotplugWatcher::spawn() {
            Ok(watcher) => self.hotplug = Some(watcher),
            Err(error) => log::warn!("hot-plug listener unavailable: {error}"),
        }
    }

    fn restart_watcher(&mut self) {
        self.watcher = None;
        if !self.config.engine_active() {
            return;
        }
        let watched_exes: Vec<String> = self
            .config
            .rules
            .iter()
            .filter(|rule| {
                rule.enabled
                    && rule.trigger == rawm_profiles::TriggerMode::WhileProcessRunning
                    && !rule.app.exe.is_empty()
            })
            .map(|rule| rule.app.exe.clone())
            .collect();
        match Watcher::spawn(watched_exes) {
            Ok(watcher) => self.watcher = Some(watcher),
            Err(error) => log::warn!("auto-profile watcher unavailable: {error}"),
        }
    }

    fn refresh_profiles_cache(&mut self) {
        if let Ok(profiles) = self.store.list() {
            self.profiles_cache = profiles
                .into_iter()
                .map(|profile| (profile.id, profile.name))
                .collect();
        }
    }

    fn scan_devices(&mut self) {
        let mut devices = match self.transport.enumerate() {
            Ok(devices) => devices,
            Err(error) => {
                log::warn!("device enumeration failed: {error}");
                return;
            }
        };
        // Prefer wired USB endpoints over 2.4G receivers for the same model so a
        // mouse connected via cable while its dongle stays plugged in appears once.
        devices.sort_by_key(|info| match info.model().map(|m| m.transport) {
            Some(Transport::Wired) => 0u8,
            _ => 1u8,
        });
        for info in devices {
            self.open_device_if_preferred(info, false);
        }
    }

    fn open_device_if_preferred(
        &mut self,
        info: rawm_hid::HidDeviceInfo,
        apply_profile_on_open: bool,
    ) {
        if !info.is_rawm() || !info.is_vendor_collection() {
            return;
        }
        let Some(model) = info.model() else {
            return;
        };
        if self
            .sessions
            .iter()
            .any(|session| session.info.stable_id() == info.stable_id())
        {
            return;
        }
        if model.transport == Transport::Wireless24G
            && self.sessions.iter().any(|s| {
                s.model.transport == Transport::Wired && same_hardware_model(s.model.id, model.id)
            })
        {
            log::debug!(
                "skipping duplicate 2.4G interface for {} while wired USB is attached",
                model.name
            );
            return;
        }
        match DeviceSession::open(self.transport.as_mut(), info) {
            Ok(mut session) => {
                if model.transport == Transport::Wired {
                    let mut carry_battery = None;
                    let mut carry_charging = false;
                    self.sessions.retain(|existing| {
                        let dup_24g = existing.model.transport == Transport::Wireless24G
                            && same_hardware_model(existing.model.id, model.id);
                        if dup_24g {
                            carry_battery = existing.battery_percent;
                            carry_charging = existing.charging;
                        }
                        !dup_24g
                    });
                    if session.battery_percent.is_none() {
                        session.battery_percent = carry_battery;
                        session.charging = carry_charging;
                    }
                }
                let model_id = session.model.id.to_owned();
                log::info!("connected {}", session.model.name);
                self.sessions.push(session);
                if apply_profile_on_open {
                    self.apply_startup_or_active_profile_to_model(&model_id);
                }
            }
            Err(error) => log::warn!("cannot open device: {error}"),
        }
    }

    fn tick(&mut self) {
        rawm_platform::pump_messages();

        let mut tray_commands = Vec::new();
        if let Some(tray) = &self.tray {
            while let Some(command) = tray.poll() {
                tray_commands.push(command);
            }
        }
        for command in tray_commands {
            self.handle_tray(command);
        }

        let mut watch_events = Vec::new();
        if let Some(watcher) = &self.watcher {
            while let Some(event) = watcher.try_recv() {
                watch_events.push(event);
            }
        }
        for event in watch_events {
            self.handle_watch(event);
        }

        let mut hotplug_events = Vec::new();
        if let Some(hotplug) = &self.hotplug {
            while let Some(event) = hotplug.try_recv() {
                hotplug_events.push(event);
            }
        }
        for event in hotplug_events {
            self.handle_hotplug(event);
        }

        for session in &mut self.sessions {
            if let Err(error) = session.poll() {
                log::debug!("device poll failed: {error}");
            }
        }
        self.drain_packet_logs();
        self.flush_pending_flash();
        self.refresh_state();
    }

    fn drain_packet_logs(&mut self) {
        let mut drained = Vec::new();
        for session in &mut self.sessions {
            drained.extend(session.take_packets());
        }
        for entry in drained {
            self.push_debug_entry(entry);
        }
        let dev = self.developer_trace_enabled();
        for rec in rawm_platform::logging::drain_recent() {
            if dev || rec.level == "WARN" || rec.level == "ERROR" {
                self.push_debug_entry(PacketLogEntry {
                    unix_ms: rec.unix_ms,
                    direction: PacketDirection::System,
                    device: rec.level,
                    summary: rec.target,
                    hex: rec.message,
                });
            }
        }
    }

    fn push_debug_entry(&mut self, entry: PacketLogEntry) {
        if self.packet_log.len() >= MAX_PACKET_LOG {
            self.packet_log.pop_front();
        }
        self.packet_log.push_back(entry);
    }

    fn developer_trace_enabled(&self) -> bool {
        self.args.debug || self.config.debug_mode == DebugMode::Developer
    }

    fn trace_dev(
        &mut self,
        direction: PacketDirection,
        device: impl Into<String>,
        summary: impl Into<String>,
        detail: impl Into<String>,
    ) {
        if !self.developer_trace_enabled() {
            return;
        }
        let unix_ms = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| u64::try_from(d.as_millis()).unwrap_or(u64::MAX))
            .unwrap_or(0);
        self.push_debug_entry(PacketLogEntry {
            unix_ms,
            direction,
            device: device.into(),
            summary: summary.into(),
            hex: detail.into(),
        });
    }

    fn flush_pending_flash(&mut self) {
        let now = Instant::now();
        for session in &mut self.sessions {
            let Some(deadline) = session.flash_deadline else {
                continue;
            };
            if now < deadline {
                continue;
            }
            // Flash is only written when no auto-profile is active; the
            // deadline is never set while one is.
            if self.engine.active_rule().is_some() {
                session.flash_deadline = None;
                continue;
            }
            match session.save_to_flash() {
                Ok(()) => log::debug!("configuration saved to flash"),
                Err(error) => log::warn!("flash save failed: {error}"),
            }
        }
        self.drain_packet_logs();
    }

    fn handle(&mut self, event: DaemonEvent) {
        match event {
            DaemonEvent::Ipc(request, reply) => {
                let req_label = describe_request(&request);
                let is_poll = matches!(
                    request,
                    Request::Ping | Request::GetState | Request::GetConfig | Request::GetDebugLog
                );
                let response = self.handle_request(request);
                if !is_poll {
                    let resp_label = match &response {
                        Response::Ok => "Ok".to_owned(),
                        Response::Error { message } => format!("Error({message})"),
                        _ => "Data".to_owned(),
                    };
                    self.trace_dev(PacketDirection::Ipc, "IPC", req_label, resp_label);
                }
                self.drain_packet_logs();
                self.refresh_state();
                let _ = reply.send(response);
            }
        }
    }

    fn handle_watch(&mut self, event: WatchEvent) {
        self.trace_dev(
            PacketDirection::Watcher,
            "Watcher",
            match &event {
                WatchEvent::FocusChanged(_) => "FocusChanged",
                WatchEvent::ProcessStarted(_) => "ProcessStarted",
                WatchEvent::ProcessExited(_) => "ProcessExited",
            },
            format!("{event:?}"),
        );
        let input = match event {
            WatchEvent::FocusChanged(identity) => EngineInput::FocusChanged(identity),
            WatchEvent::ProcessStarted(identity) => EngineInput::ProcessStarted(identity),
            WatchEvent::ProcessExited(identity) => EngineInput::ProcessExited(identity),
        };
        if let Some(decision) = self.engine.evaluate(input) {
            self.apply_decision(decision);
        }
    }

    fn handle_hotplug(&mut self, event: HotplugEvent) {
        self.trace_dev(
            PacketDirection::System,
            "Hotplug",
            match &event {
                HotplugEvent::Arrived(_) => "DeviceArrived",
                HotplugEvent::Removed(_) => "DeviceRemoved",
            },
            format!("{event:?}"),
        );
        match event {
            HotplugEvent::Arrived(info) => {
                self.open_device_if_preferred(info, true);
            }
            HotplugEvent::Removed(info) => {
                let id = info.stable_id();
                let prev_ids: Vec<String> =
                    self.sessions.iter().map(|s| s.info.stable_id()).collect();
                self.sessions
                    .retain(|session| session.info.stable_id() != id);
                // If a wired mouse was unplugged while its 2.4G dongle stayed attached,
                // seamlessly fall back to the 2.4G session and re-apply active profile.
                self.scan_devices();
                let new_models: Vec<String> = self
                    .sessions
                    .iter()
                    .filter(|s| !prev_ids.contains(&s.info.stable_id()))
                    .map(|s| s.model.id.to_owned())
                    .collect();
                for model_id in new_models {
                    self.apply_startup_or_active_profile_to_model(&model_id);
                }
            }
        }
    }

    fn handle_tray(&mut self, command: TrayCommand) {
        match command {
            TrayCommand::Open => self.open_ui(),
            TrayCommand::Exit => self.begin_shutdown(),
            TrayCommand::TogglePause => {
                self.config.auto_profiles_paused = !self.config.auto_profiles_paused;
                self.persist_config();
                if let Some(decision) = self.engine.set_config(self.config.clone()) {
                    self.apply_decision(decision);
                }
                self.restart_watcher();
            }
            TrayCommand::SwitchProfile(id) => {
                if let Ok(profile) = self.store.load(&id) {
                    self.apply_profile(&profile);
                }
            }
            TrayCommand::SwitchDpi(stage) => {
                if let Some(session) = self.sessions.first_mut() {
                    let mut param = session.param.clone();
                    let index = usize::from(stage).min(param.dpi_levels.len() - 1);
                    let cpi = u16::try_from(param.dpi_levels[index]).unwrap_or(param.cpi_x);
                    if cpi > 0 {
                        param.cpi_x = cpi;
                        param.cpi_y = cpi;
                        param.split_xy = false;
                        if let Err(error) = session.write_param(param) {
                            log::warn!("DPI switch failed: {error}");
                        } else if self.engine.active_rule().is_none() {
                            session.flash_deadline = Some(Instant::now() + FLASH_DEBOUNCE);
                        }
                    }
                }
            }
        }
    }

    fn apply_decision(&mut self, decision: SwitchDecision) {
        log::info!(
            "auto-profile decision: {:?} -> {:?}",
            decision.rule_id,
            decision.profile_ids
        );
        self.trace_dev(
            PacketDirection::Profile,
            "Engine",
            format!("{:?}", decision.reason),
            format!(
                "rule={:?} profiles={:?}",
                decision.rule_id, decision.profile_ids
            ),
        );

        // Capture each connected device's pre-rule RAM settings once when entering
        // a rule so reverting cleanly restores devices even without a saved default.
        if decision.rule_id.is_some() && self.pre_rule_baselines.is_empty() {
            self.pre_rule_baselines = self
                .sessions
                .iter()
                .map(|s| DeviceBaseline {
                    device_id: s.info.stable_id(),
                    model_id: s.model.id.to_owned(),
                    param: s.param.clone(),
                    keys: s.keys,
                    lighting: s.lighting,
                    sleep_time: s.sleep_time,
                })
                .collect();
        }

        let mut covered_models = Vec::new();
        for id in &decision.profile_ids {
            match self.store.load(id) {
                Ok(profile) => {
                    covered_models.push(profile.model_id.clone());
                    let _ = self.apply_profile(&profile);
                }
                Err(error) => log::warn!("cannot load profile {id}: {error}"),
            }
        }

        let macros = self.config.macros.clone();
        if decision.rule_id.is_none() {
            let baselines = std::mem::take(&mut self.pre_rule_baselines);
            for baseline in baselines {
                if covered_models
                    .iter()
                    .any(|m| same_hardware_model(m, &baseline.model_id))
                {
                    continue;
                }
                if let Some(session) = self.sessions.iter_mut().find(|s| {
                    s.info.stable_id() == baseline.device_id
                        || same_hardware_model(s.model.id, &baseline.model_id)
                }) {
                    let _ = session.write_param(baseline.param);
                    let _ = session.write_keys_with_macros(baseline.keys, &macros);
                    let _ = session.write_lighting(baseline.lighting);
                    let _ = session.write_sleep_time(baseline.sleep_time);
                }
            }
        }

        self.state.active_rule = decision.rule_id.clone();
        self.state.active_rule_name = decision.rule_id.as_ref().and_then(|rule_id| {
            self.config
                .rules
                .iter()
                .find(|rule| &rule.id == rule_id)
                .map(|rule| rule.name.clone())
        });
        if decision.profile_ids.is_empty() {
            self.state.active_profile = None;
            self.state.active_profile_name = None;
        }
    }

    /// Applies the configured `auto_profiles_default` profile to matching devices
    /// on startup when no auto-profile rule is currently active (RAM-only, no `0x34`).
    fn apply_default_profile_if_idle(&mut self) {
        if self.engine.active_rule().is_some() {
            return;
        }
        let Some(default_id) = self.config.auto_profiles_default.clone() else {
            return;
        };
        match self.store.load(&default_id) {
            Ok(profile) => {
                if self.apply_profile(&profile) {
                    log::info!(
                        "applied startup default profile '{}' ({})",
                        profile.name,
                        profile.id
                    );
                    self.trace_dev(
                        PacketDirection::Profile,
                        "Startup",
                        "DefaultProfileApplied",
                        format!("profile={} ({})", profile.name, profile.id),
                    );
                }
            }
            Err(error) => log::warn!("cannot load default profile {default_id}: {error}"),
        }
    }

    fn apply_startup_or_active_profile_to_model(&mut self, model_id: &str) {
        let target_id = self
            .state
            .active_profile
            .clone()
            .or_else(|| self.config.auto_profiles_default.clone());
        let Some(profile_id) = target_id else {
            return;
        };
        if let Ok(profile) = self.store.load(&profile_id)
            && same_hardware_model(&profile.model_id, model_id)
        {
            let _ = self.apply_profile(&profile);
        }
    }

    fn apply_profile(&mut self, profile: &Profile) -> bool {
        let mut applied_any = false;
        let macros = &self.config.macros;
        for session in &mut self.sessions {
            if !same_hardware_model(session.model.id, &profile.model_id) {
                continue;
            }
            applied_any = true;
            // Auto-profile switches write to device RAM only: `0x34` is never
            // sent here, so the onboard flash profile is preserved.
            if let Some(param) = profile.mouse.clone()
                && let Err(error) = session.write_param(param)
            {
                log::warn!("cannot apply parameters: {error}");
            }
            if let Some(keys) = profile.buttons
                && let Err(error) = session.write_keys_with_macros(keys, macros)
            {
                log::warn!("cannot apply buttons: {error}");
            }
            if let Some(lighting) = profile.lighting
                && let Err(error) = session.write_lighting(lighting)
            {
                log::warn!("cannot apply lighting: {error}");
            }
            if let Some(sleep_time) = profile.sleep_time
                && let Err(error) = session.write_sleep_time(sleep_time)
            {
                log::warn!("cannot apply sleep time: {error}");
            }
        }
        if applied_any {
            self.state.active_profile = Some(profile.id.clone());
            self.state.active_profile_name = Some(profile.name.clone());
        }
        applied_any
    }

    fn handle_request(&mut self, request: Request) -> Response {
        match request {
            Request::Ping => Response::Ok,
            Request::OpenUi => {
                self.open_ui();
                Response::Ok
            }
            Request::GetState => {
                self.refresh_state();
                Response::State(Box::new(self.state.clone()))
            }
            Request::GetConfig => Response::Config(Box::new(self.config.clone())),
            Request::ListProfiles => match self.store.list() {
                Ok(profiles) => {
                    self.profiles_cache = profiles
                        .iter()
                        .map(|p| (p.id.clone(), p.name.clone()))
                        .collect();
                    Response::Profiles { profiles }
                }
                Err(error) => Response::Error {
                    message: error.to_string(),
                },
            },
            Request::ApplyProfile { id } => match self.store.load(&id) {
                Ok(profile) => {
                    if self.apply_profile(&profile) {
                        Response::Ok
                    } else {
                        Response::Error {
                            message: format!(
                                "no connected device matches profile model {}",
                                profile.model_id
                            ),
                        }
                    }
                }
                Err(error) => Response::Error {
                    message: error.to_string(),
                },
            },
            Request::SaveProfile { profile } => match self.store.save(&profile) {
                Ok(()) => {
                    self.refresh_profiles_cache();
                    if self.engine.active_rule().is_none() {
                        self.state.active_profile = Some(profile.id.clone());
                        self.state.active_profile_name = Some(profile.name.clone());
                    }
                    Response::Ok
                }
                Err(error) => Response::Error {
                    message: error.to_string(),
                },
            },
            Request::DeleteProfile { id } => match self.store.delete(&id) {
                Ok(()) => {
                    self.refresh_profiles_cache();
                    Response::Ok
                }
                Err(error) => Response::Error {
                    message: error.to_string(),
                },
            },
            Request::SetConfig { config } => {
                self.config = *config;
                sync_log_level(&self.config, self.args.debug);
                self.persist_config();
                if let Some(decision) = self.engine.set_config(self.config.clone()) {
                    self.apply_decision(decision);
                } else if self.engine.active_rule().is_none() && self.state.active_profile.is_none()
                {
                    self.apply_default_profile_if_idle();
                }
                self.restart_watcher();
                Response::Config(Box::new(self.config.clone()))
            }
            Request::SetDpi {
                device,
                dpi_x,
                dpi_y,
            } => self.with_session(&device, |session| {
                let mut param = session.param.clone();
                param.cpi_x = dpi_x;
                param.cpi_y = dpi_y;
                param.split_xy = dpi_x != dpi_y;
                session.write_param(param)
            }),
            Request::SetPollingRate { device, rate } => self.with_session(&device, |session| {
                let mut param = session.param.clone();
                param.polling_rate = rate;
                session.write_param(param)
            }),
            Request::SetMouseParam { device, param } => {
                self.with_session(&device, |session| session.write_param(*param))
            }
            Request::SetSleepTime { device, seconds } => {
                self.with_session(&device, |session| session.write_sleep_time(seconds))
            }
            Request::SetLighting { device, lighting } => {
                self.with_session(&device, |session| session.write_lighting(lighting))
            }
            Request::SetButtons { device, buttons } => {
                let macros = self.config.macros.clone();
                self.with_session(&device, |session| {
                    session.write_keys_with_macros(buttons, &macros)
                })
            }
            Request::GetDebugLog => Response::DebugLog {
                packets: self.packet_log.iter().cloned().collect(),
            },
            Request::ClearDebugLog => {
                self.packet_log.clear();
                Response::Ok
            }
            Request::SaveToOnboard { device, slot } => {
                let macros = self.config.macros.clone();
                self.with_session(&device, |session| {
                    session.save_slot_to_flash_with_macros(slot, &macros)
                })
            }
            Request::Restore { device } => self.with_session(&device, |session| session.restore()),
            Request::Reboot { device } => self.with_session(&device, |session| session.reboot()),
            Request::Shutdown => {
                self.begin_shutdown();
                Response::Ok
            }
        }
    }

    fn with_session(
        &mut self,
        device: &str,
        action: impl FnOnce(&mut DeviceSession) -> Result<()>,
    ) -> Response {
        let Some(session) = self
            .sessions
            .iter_mut()
            .find(|session| session.info.stable_id() == device)
        else {
            return Response::Error {
                message: format!("unknown device: {device}"),
            };
        };
        match action(session) {
            Ok(()) => {
                // A manual edit schedules a debounced flash write, but only
                // when no auto-profile is active.
                if self.engine.active_rule().is_none() {
                    session.flash_deadline = Some(Instant::now() + FLASH_DEBOUNCE);
                }
                Response::Ok
            }
            Err(error) => Response::Error {
                message: error.to_string(),
            },
        }
    }

    fn persist_config(&mut self) {
        if let Err(error) = self.store.save_config(&self.config) {
            log::warn!("cannot persist configuration: {error}");
        }
    }

    fn refresh_state(&mut self) {
        self.state.devices = self.sessions.iter().map(DeviceSession::snapshot).collect();
        self.state.paused = self.config.auto_profiles_paused;
        self.state.mock = self.args.mock;
        self.state.running = true;

        if let Some(tray) = &mut self.tray {
            let primary = self.sessions.first();
            let dpi_stages = primary
                .map(|session| {
                    session
                        .param
                        .dpi_levels
                        .iter()
                        .enumerate()
                        .filter(|(_, val)| **val > 0)
                        .map(|(idx, val)| (idx as u8, *val))
                        .collect::<Vec<_>>()
                })
                .unwrap_or_default();
            let active_dpi_stage = primary.and_then(|session| {
                dpi_stages
                    .iter()
                    .find(|(_, val)| *val == u32::from(session.param.cpi_x))
                    .map(|(idx, _)| *idx)
            });
            let tray_state = TrayState {
                device_label: primary
                    .map(|session| session.model.name.to_owned())
                    .unwrap_or_else(|| "No device".to_owned()),
                battery_percent: primary.and_then(|session| session.battery_percent),
                charging: primary.is_some_and(|session| session.charging),
                polling_rate_hz: primary.map(|session| session.param.polling_rate),
                dpi: primary.map(|session| session.param.cpi_x),
                power_mode_label: primary
                    .map(|session| match session.param.power_mode {
                        1 => "LP".to_owned(),
                        2 => "HP".to_owned(),
                        _ => "Office".to_owned(),
                    })
                    .unwrap_or_default(),
                active_profile_id: self.state.active_profile.clone(),
                active_profile_label: self
                    .state
                    .active_profile_name
                    .clone()
                    .unwrap_or_else(|| "Default".to_owned()),
                profiles: self.profiles_cache.clone(),
                dpi_stages,
                active_dpi_stage,
                paused: self.config.auto_profiles_paused,
                connected: !self.sessions.is_empty(),
            };
            tray.update(&tray_state);
            self.state.tray_error = tray.last_error();
        } else if self.state.tray_error.is_none() {
            self.state.tray_error = Some("system tray initialization failed".to_owned());
        }
    }

    fn begin_shutdown(&mut self) {
        self.shutdown = true;
        self.state.running = false;
        self.state.shutting_down = true;
        let _ = close_existing_window("OpenRawmHub");
    }

    fn open_ui(&mut self) {
        if focus_existing_window("OpenRawmHub") {
            return;
        }
        if let Some(child) = &mut self.ui_child
            && matches!(child.try_wait(), Ok(None))
        {
            return;
        }
        let Ok(exe) = std::env::current_exe() else {
            return;
        };
        let mut command = std::process::Command::new(exe);
        command.arg("--ui");
        if self.args.mock {
            command.arg("--mock");
        }
        if self.args.debug {
            command.arg("--debug");
        }
        match command.spawn() {
            Ok(child) => self.ui_child = Some(child),
            Err(error) => log::warn!("cannot start the UI: {error}"),
        }
    }
}

fn sync_log_level(config: &AppConfig, cli_debug: bool) {
    let level = if cli_debug || config.debug_mode == DebugMode::Developer {
        log::LevelFilter::Debug
    } else if config.debug_mode == DebugMode::Standard || config.debug_tab {
        log::LevelFilter::Info
    } else {
        log::LevelFilter::Warn
    };
    rawm_platform::logging::set_level(level);
}

fn describe_request(request: &Request) -> String {
    match request {
        Request::Ping => "Ping".to_owned(),
        Request::OpenUi => "OpenUi".to_owned(),
        Request::GetState => "GetState".to_owned(),
        Request::GetConfig => "GetConfig".to_owned(),
        Request::ListProfiles => "ListProfiles".to_owned(),
        Request::ApplyProfile { id } => format!("ApplyProfile({id})"),
        Request::SaveProfile { profile } => format!("SaveProfile({})", profile.id),
        Request::DeleteProfile { id } => format!("DeleteProfile({id})"),
        Request::SetConfig { .. } => "SetConfig".to_owned(),
        Request::SetDpi { dpi_x, dpi_y, .. } => format!("SetDpi({dpi_x}x{dpi_y})"),
        Request::SetPollingRate { rate, .. } => format!("SetPollingRate({rate})"),
        Request::SetMouseParam { param, .. } => {
            format!(
                "SetMouseParam(dpi={}, {}hz)",
                param.cpi_x, param.polling_rate
            )
        }
        Request::SetSleepTime { seconds, .. } => format!("SetSleepTime({seconds}s)"),
        Request::SetLighting { lighting, .. } => format!("SetLighting(mode={})", lighting.mode),
        Request::SetButtons { .. } => "SetButtons".to_owned(),
        Request::GetDebugLog => "GetDebugLog".to_owned(),
        Request::ClearDebugLog => "ClearDebugLog".to_owned(),
        Request::SaveToOnboard { slot, .. } => match slot {
            Some(s) => format!("SaveToOnboard(0x34, slot={s})"),
            None => "SaveToOnboard(0x34)".to_owned(),
        },
        Request::Restore { .. } => "Restore".to_owned(),
        Request::Reboot { .. } => "Reboot".to_owned(),
        Request::Shutdown => "Shutdown".to_owned(),
    }
}

fn serve(endpoint: String, sender: Sender<DaemonEvent>) {
    let mut server = match Server::bind(&endpoint) {
        Ok(server) => server,
        Err(error) => {
            log::error!("cannot bind the IPC endpoint: {error}");
            return;
        }
    };
    loop {
        match server.accept() {
            Ok(stream) => {
                let sender = sender.clone();
                std::thread::spawn(move || handle_connection(stream, sender));
            }
            Err(error) => {
                log::warn!("IPC accept failed: {error}");
                return;
            }
        }
    }
}

fn handle_connection(mut stream: Box<dyn Stream>, sender: Sender<DaemonEvent>) {
    loop {
        let Ok(Some(line)) = stream.read_line() else {
            return;
        };
        let Ok(request) = serde_json::from_str::<Request>(&line) else {
            continue;
        };
        let (reply_tx, reply_rx) = channel();
        if sender.send(DaemonEvent::Ipc(request, reply_tx)).is_err() {
            return;
        }
        let Ok(response) = reply_rx.recv() else {
            return;
        };
        let payload = match serde_json::to_string(&response) {
            Ok(payload) => payload,
            Err(error) => {
                log::error!("IPC response serialization failed: {error}");
                return;
            }
        };
        if stream.write_line(&payload).is_err() {
            return;
        }
    }
}
